//! Interactive transactions: `$transaction(callback, options)` of a client, as Prisma
//! 7.10.1 runs them with adapter-pg (`getPrismaClient`'s `_transactionWithCallback`,
//! the client engine's `TransactionManager`, adapter-pg's `startTransaction`):
//!
//! 1. start: `pool.connect()`, `BEGIN` and, with an `isolationLevel`, `SET TRANSACTION
//!    ISOLATION LEVEL <level>` on that connection, raced against `maxWait` (2 s): when
//!    that passes first, the client throws P2028 ("Unable to start a transaction in the
//!    given time") and the start, once it is done, is rolled back and released;
//! 2. `result = await callback(tx)`: `tx` is an object of this module
//!    ([`js::node::opaque_value`]) that the translated code passes around (to the
//!    application's own methods too) and hands back with each query, which then runs
//!    on the transaction's connection ([`queryable`]); its own `transaction` nodes then
//!    run on it directly (no nested `BEGIN`);
//! 3. `COMMIT` when the callback's promise is fulfilled (the result is what
//!    `$transaction` gives), `ROLLBACK` and the callback's error when it is rejected
//!    (an `HttpException` thrown inside included); the connection goes back to the pool;
//! 4. the `timeout` (5 s) timer: when it fires while the transaction runs, `ROLLBACK`
//!    (after the statement on the wire), and from then on every query and the commit
//!    throw P2028 ("expired transaction"), whose `meta` holds the time it took (its
//!    reads are refused). A query or commit on a committed or rolled-back transaction
//!    throws P2028 as well.

use std::any::Any;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use super::adapter::PgQueryable;
use super::client::{Client, client_of, failure, known_error, refuse, string_arg};
use super::plan::Failure;
use crate::js::promise::{self, Promise};
use crate::js::{self, Value};
use crate::pg::Pool;
use crate::{Outcome, Thrown, io};

/// `transactionOptions` of the client: Prisma's defaults (the frontend refuses the
/// `PrismaClient` option that changes them).
const MAX_WAIT: f64 = 2000.0;
const TIMEOUT: f64 = 5000.0;

/// What the `tx` object is, for messages.
const WHAT: &str = "Prisma interactive transaction client";

/// An interactive transaction: the `tx` of `$transaction(async (tx) => ...)`.
pub struct Tx {
    client: Arc<Client>,
    queryable: Arc<PgQueryable>,
    state: Mutex<State>,
    timeout: f64,
    /// When it started running (`startedAt`), for the time a timeout error reports.
    started: Instant,
    timer: Mutex<Option<u64>>,
    /// What waits for a closing transaction to be closed (`tx.closing`).
    waiting: Mutex<Vec<Box<dyn FnOnce() + Send>>>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum State {
    Running,
    /// Its `COMMIT` or `ROLLBACK` is on the way.
    Closing(Closed),
    Closed(Closed),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Closed {
    Committed,
    RolledBack,
    TimedOut,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The client and, inside an interactive transaction, the transaction a query names:
/// the key of a class that extends `PrismaClient`, or a `tx` object.
pub(super) fn target(value: Option<&Value>) -> Result<(Arc<Client>, Option<Arc<Tx>>), Thrown> {
    match value {
        Some(Value::String(key)) => Ok((client_of(&key.to_string_lossy())?, None)),
        Some(value) => match js::node::opaque_of::<Tx>(value) {
            Some(tx) => Ok((Arc::clone(&tx.client), Some(tx))),
            None => Err(refuse(
                "a Prisma query on a value that is neither a client nor the client of an interactive transaction",
            )),
        },
        None => Err(refuse("a Prisma query without its client")),
    }
}

/// What a query's plan runs on: the pool, or the connection of the transaction it is
/// part of (`getTransaction(txInfo, 'query')`: P2028 when that one is closed).
pub(super) fn queryable(
    client: &Arc<Client>,
    tx: Option<&Tx>,
    model: Option<&str>,
) -> Result<Arc<PgQueryable>, Thrown> {
    match tx {
        None => Ok(Arc::new(PgQueryable::new(client.pool()))),
        Some(tx) => match *lock(&tx.state) {
            State::Running => Ok(Arc::clone(&tx.queryable)),
            State::Closing(closed) | State::Closed(closed) => {
                Err(tx.closed_error(closed, "query", model))
            }
        },
    }
}

impl Tx {
    /// The error of an operation on a closed transaction (`#getActiveOrClosingTransaction`),
    /// as the client throws it: a query's through the request handler (`meta` is
    /// `{ modelName }` for a model's query), a commit's as the engine threw it.
    fn closed_error(&self, closed: Closed, operation: &str, model: Option<&str>) -> Thrown {
        // `UserFacingError`'s `meta ?? {}`, with `modelName` first for a model's query.
        let model_meta = || match model {
            Some(model) => Value::object(vec![("modelName", Value::str(model))]),
            None => Value::from_object(js::Object::new()),
        };
        let (message, meta) = match closed {
            Closed::Committed => (
                format!(
                    "Transaction already closed: A {operation} cannot be executed on a committed transaction."
                ),
                model_meta(),
            ),
            Closed::RolledBack => (
                format!(
                    "Transaction already closed: A {operation} cannot be executed on a transaction that was rolled back."
                ),
                model_meta(),
            ),
            // `{ operation, timeout, timeTaken }`: the time taken is not reproduced.
            Closed::TimedOut => (
                format!(
                    "A {operation} cannot be executed on an expired transaction. The timeout for this transaction was {} ms, however {} ms passed since the start of the transaction. Consider increasing the interactive transaction timeout or doing less work in the transaction.",
                    self.timeout,
                    self.started.elapsed().as_millis()
                ),
                js::node::opaque_value(
                    "`meta` of a Prisma transaction timeout error (its `timeTaken` is a duration)",
                    Arc::new(()),
                ),
            ),
        };
        known_error("P2028", &format!("Transaction API error: {message}"), meta)
    }

    fn state(&self) -> State {
        *lock(&self.state)
    }

    /// `#closeTransaction(tx, status)`: `sql` (`COMMIT` or `ROLLBACK`) and the release,
    /// then `done` with its result, once the transaction is closed.
    fn close(
        self: &Arc<Self>,
        closed: Closed,
        sql: &'static str,
        done: impl FnOnce(Result<(), Failure>) + Send + 'static,
    ) {
        *lock(&self.state) = State::Closing(closed);
        if let Some(id) = lock(&self.timer).take() {
            js::timers::cancel(id);
        }
        let tx = Arc::clone(self);
        let queryable = Arc::clone(&self.queryable);
        io::spawn(async move { queryable.finish(sql).await }, move |result| {
            *lock(&tx.state) = State::Closed(closed);
            done(result);
            let waiting = std::mem::take(&mut *lock(&tx.waiting));
            for then in waiting {
                then();
            }
        });
    }

    /// Runs `then` once the transaction is closed (at once when it is).
    fn when_closed(self: &Arc<Self>, then: impl FnOnce(Closed) + Send + 'static) {
        match self.state() {
            State::Closed(closed) => then(closed),
            State::Closing(closed) => lock(&self.waiting).push(Box::new(move || then(closed))),
            State::Running => unreachable!("waits only for a closing transaction"),
        }
    }
}

/// `prisma.transaction(key, callback, options)`: `$transaction(callback, options)`.
pub fn transaction(args: Vec<Value>) -> Outcome {
    let client = client_of(&string_arg(&args, 0))?;
    let Some(callback) = args.get(1).and_then(Value::as_function) else {
        return Err(refuse(
            "`$transaction()` of a value that is no function (its array form is not supported yet)",
        ));
    };
    let (max_wait, timeout, isolation) = options(args.get(2))?;
    let pool = client.pool();
    let promise = Promise::pending();
    let settle = Arc::clone(&promise);
    io::spawn(
        start(pool, isolation, max_wait),
        move |started| match started {
            Err(Start::TimedOut) => settle.settle(Err(known_error(
                "P2028",
                "Transaction API error: Unable to start a transaction in the given time.",
                Value::from_object(js::Object::new()),
            ))),
            Err(Start::Failed(error)) => settle.settle(Err(failure(&client, None, error))),
            Ok(queryable) => run(client, Arc::new(queryable), callback, timeout, settle),
        },
    );
    Ok(Value::Promise(promise))
}

/// `maxWait`, `timeout` and the SQL of `isolationLevel` (`#convertIsolationLevel`).
fn options(value: Option<&Value>) -> Result<(f64, f64, Option<&'static str>), Thrown> {
    let value = match value {
        // `options?.maxWait ?? default`
        None | Some(Value::Undefined | Value::Null) => return Ok((MAX_WAIT, TIMEOUT, None)),
        Some(value @ Value::Object(_)) => value,
        Some(_) => {
            return Err(refuse("options of `$transaction()` that are no object"));
        }
    };
    let millis = |key: &str, default: f64| -> Result<f64, Thrown> {
        match js::get(value, key)? {
            Value::Undefined => Ok(default),
            // Prisma refuses 0 (`timeout is required`), Node's timers clamp the rest.
            Value::Number(n) if (1.0..=2_147_483_647.0).contains(&n) => Ok(n),
            _ => Err(refuse(format!(
                "a `{key}` option of `$transaction()` that is no number of milliseconds from 1 to 2147483647"
            ))),
        }
    };
    let isolation = match js::get(value, "isolationLevel")? {
        Value::Undefined => None,
        Value::String(level) => Some(match level.to_string_lossy().as_str() {
            "ReadUncommitted" => "READ UNCOMMITTED",
            "ReadCommitted" => "READ COMMITTED",
            "RepeatableRead" => "REPEATABLE READ",
            "Serializable" => "SERIALIZABLE",
            other => {
                return Err(refuse(format!(
                    "the isolation level `{other}` of `$transaction()` (Prisma throws an error whose text is not reproduced)"
                )));
            }
        }),
        _ => {
            return Err(refuse(
                "an `isolationLevel` option of `$transaction()` that is no string",
            ));
        }
    };
    Ok((
        millis("maxWait", MAX_WAIT)?,
        millis("timeout", TIMEOUT)?,
        isolation,
    ))
}

enum Start {
    TimedOut,
    Failed(Failure),
}

/// `driverAdapter.startTransaction(isolationLevel)` raced against the `maxWait` timer;
/// a start that loses is rolled back and released once it is done
/// (`#discardStartedTransaction`). It is no task of its own until then: its place in the
/// queue for a connection is taken on the first poll ([`io::spawn`]).
async fn start(
    pool: Arc<Pool>,
    isolation: Option<&'static str>,
    max_wait: f64,
) -> Result<PgQueryable, Start> {
    let mut starting = Box::pin(PgQueryable::start(pool, isolation));
    match tokio::time::timeout(Duration::from_secs_f64(max_wait / 1000.0), &mut starting).await {
        Ok(started) => started.map_err(Start::Failed),
        Err(_) => {
            tokio::spawn(async move {
                if let Ok(queryable) = starting.await {
                    let _ = queryable.finish("ROLLBACK").await;
                }
            });
            Err(Start::TimedOut)
        }
    }
}

/// The started transaction: its timeout timer, `await callback(tx)`, then the commit or
/// the rollback; `settle` gets the result.
fn run(
    client: Arc<Client>,
    queryable: Arc<PgQueryable>,
    callback: js::Function,
    timeout: f64,
    settle: Arc<Promise>,
) {
    let tx = Arc::new(Tx {
        client,
        queryable,
        state: Mutex::new(State::Running),
        timeout,
        started: Instant::now(),
        timer: Mutex::new(None),
        waiting: Mutex::new(Vec::new()),
    });
    // `#startTransactionTimeout`
    let (fired, id) = js::timers::timer(timeout);
    *lock(&tx.timer) = Some(id);
    let timed = Arc::clone(&tx);
    fired.then(move |_| {
        if timed.state() == State::Running {
            lock(&timed.timer).take();
            timed.close(Closed::TimedOut, "ROLLBACK", |_| {});
        }
    });
    let client = js::node::opaque_value(WHAT, Arc::clone(&tx) as Arc<dyn Any + Send + Sync>);
    let returned = match callback.call(vec![client]) {
        Ok(value) => promise::to_promise(value),
        Err(error) => Promise::settled(Err(error)),
    };
    returned.then(move |result| match result {
        Ok(value) => commit(tx, value, settle),
        Err(error) => rollback(tx, error, settle),
    });
}

/// `transaction('commit')`: `COMMIT`, then `$transaction` gives the callback's result.
/// On a transaction that is closed (it timed out) the commit throws, and so does the
/// rollback that follows, whose error is dropped: the commit's error is thrown.
fn commit(tx: Arc<Tx>, value: Value, settle: Arc<Promise>) {
    match tx.state() {
        State::Running => {
            let owner = Arc::clone(&tx);
            tx.close(Closed::Committed, "COMMIT", move |result| {
                settle.settle(match result {
                    Ok(()) => Ok(value),
                    Err(error) => Err(failure(&owner.client, None, error)),
                });
            });
        }
        State::Closing(_) | State::Closed(_) => {
            let owner = Arc::clone(&tx);
            tx.when_closed(move |closed| {
                settle.settle(Err(owner.closed_error(closed, "commit", None)));
            });
        }
    }
}

/// `transaction('rollback')` (its error dropped), then the callback's error is thrown.
fn rollback(tx: Arc<Tx>, error: Thrown, settle: Arc<Promise>) {
    match tx.state() {
        State::Running => tx.close(Closed::RolledBack, "ROLLBACK", move |_| {
            settle.settle(Err(error));
        }),
        State::Closing(_) | State::Closed(_) => tx.when_closed(move |_| settle.settle(Err(error))),
    }
}
