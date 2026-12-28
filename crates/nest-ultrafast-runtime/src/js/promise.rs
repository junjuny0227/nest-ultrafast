//! Promises, `async` functions and the microtask queue, with the ordering of the
//! ECMAScript specification (and so of V8).
//!
//! A JavaScript promise is a [`Promise`]: pending with a list of reactions, or settled.
//! Settling one queues a job per reaction on the realm's microtask queue, and
//! [`run_microtasks`] runs the queue until it is empty, as Node does after each callback
//! of its event loop. Every step costs the jobs the specification gives it, so code
//! that interleaves (`Promise.all` over async calls that `await` in between) interleaves
//! in Node's order:
//!
//! - `await v` takes one job: `PromiseResolve(v)`, then `PerformPromiseThen` with the
//!   continuation ([`Await`]).
//! - An `async` function runs synchronously up to its first `await` and returns its
//!   promise ([`async_fn`]); returning a value fulfills it, returning a promise adopts
//!   it through `NewPromiseResolveThenableJob` (two more jobs), and a throw rejects it.
//! - `Promise.resolve(v)` returns a promise `v` as it is ([`promise_resolve`]).
//! - `Promise.all(array)` resolves every item and subscribes to each in order
//!   ([`promise_all`]).
//!
//! An async function body is a Rust `async` block. The block is the continuation: its
//! [`Await`]s return `Pending` once and register a reaction whose job polls the block
//! again. Nothing else ever polls it, so Rust's executor model is not involved: the
//! microtask queue is the executor.
//!
//! All of this runs under the realm lock ([`crate::realm`]): one request's handler and
//! every microtask it causes, until the queue is empty (see docs/architecture.md, "State
//! and concurrency"). A rejection is the [`Thrown`] value itself, so an awaited
//! rejection propagates with `?` like a synchronous throw.

use std::{
    collections::VecDeque,
    fmt,
    future::Future,
    pin::Pin,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    task::{Context, Poll, Wake, Waker},
};

use super::{TypeError, Value};
use crate::exception::Thrown;

/// What a settled promise holds: its value, or the reason it was rejected.
pub type Settled = Result<Value, Thrown>;

type Job = Box<dyn FnOnce() + Send>;
type Reaction = Box<dyn FnOnce(Settled) + Send>;

/// The realm's microtask queue. Only the holder of the realm lock touches it.
static MICROTASKS: Mutex<VecDeque<Job>> = Mutex::new(VecDeque::new());

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn enqueue(job: Job) {
    lock(&MICROTASKS).push_back(job);
}

/// `queueMicrotask(job)`
#[cfg(feature = "socketio")]
pub(crate) fn queue_microtask(job: impl FnOnce() + Send + 'static) {
    enqueue(Box::new(job));
}

/// `process.nextTick()`'s queue. Only the holder of the realm lock touches it.
static TICKS: Mutex<VecDeque<Job>> = Mutex::new(VecDeque::new());
/// Whether it has any, so that [`run_microtasks`] costs no lock more where nobody uses it.
static TICKING: AtomicBool = AtomicBool::new(false);

/// `process.nextTick(job)`: once the code that runs is done, in front of the microtasks it
/// queued; from a microtask, behind all of them.
pub(crate) fn next_tick(job: impl FnOnce() + Send + 'static) {
    lock(&TICKS).push_back(Box::new(job));
    TICKING.store(true, Ordering::Relaxed);
}

/// Runs the ticks, and those they add; whether there were any.
fn run_ticks() -> bool {
    if !TICKING.load(Ordering::Relaxed) {
        return false;
    }
    while crate::boot::exiting().is_none() {
        let Some(tick) = lock(&TICKS).pop_front() else {
            break;
        };
        tick();
    }
    TICKING.store(false, Ordering::Relaxed);
    true
}

/// Rejections nothing can handle any more (the promise an `async` timer callback of the
/// application returned, [`super::timers`]), in the order they happened.
static UNHANDLED: Mutex<VecDeque<Thrown>> = Mutex::new(VecDeque::new());

/// `promise` was rejected with `thrown`, and no code can see it: once the microtask queue
/// is empty, it is an uncaught exception (Node's `processPromiseRejections`, which
/// `processTicksAndRejections` runs after the queue).
pub fn unhandled(thrown: Thrown) {
    lock(&UNHANDLED).push_back(thrown);
}

/// What a function returned to code that drops it: a rejection of its promise is
/// [`unhandled`].
pub fn dropped(result: Value) {
    if let Value::Promise(promise) = result {
        promise.then(|settled| {
            if let Err(thrown) = settled {
                unhandled(thrown);
            }
        });
    }
}

/// Runs queued jobs, and the jobs they queue, until the queue is empty: what Node does
/// after the JavaScript of one event-loop callback returns; then reports the rejections
/// nothing handled ([`unhandled`]). None once the process ends
/// ([`crate::boot::exiting`]): Node runs no JavaScript after `process.exit()`.
pub fn run_microtasks() {
    loop {
        run_jobs();
        if crate::boot::exiting().is_some() {
            return;
        }
        let rejected = lock(&UNHANDLED).pop_front();
        match rejected {
            Some(thrown) => super::timers::uncaught(thrown, true),
            None => return,
        }
    }
}

/// The queued jobs alone: in the middle of what is one callback in Node, whose end is the
/// next [`run_microtasks`].
pub(crate) fn run_jobs() {
    run_ticks();
    while crate::boot::exiting().is_none() {
        let job = lock(&MICROTASKS).pop_front();
        match job {
            Some(job) => job(),
            None if run_ticks() => {}
            None => return,
        }
    }
}

enum State {
    Pending(Vec<Reaction>),
    Settled(Settled),
}

/// A JavaScript promise.
pub struct Promise {
    state: Mutex<State>,
}

impl fmt::Debug for Promise {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.state.try_lock().as_deref() {
            Ok(State::Pending(_)) => f.write_str("Promise { <pending> }"),
            Ok(State::Settled(Ok(value))) => write!(f, "Promise {{ {value:?} }}"),
            Ok(State::Settled(Err(thrown))) => write!(f, "Promise {{ <rejected> {thrown:?} }}"),
            Err(_) => f.write_str("Promise { <busy> }"),
        }
    }
}

impl Promise {
    pub fn pending() -> Arc<Promise> {
        Arc::new(Promise {
            state: Mutex::new(State::Pending(Vec::new())),
        })
    }

    pub fn settled(result: Settled) -> Arc<Promise> {
        Arc::new(Promise {
            state: Mutex::new(State::Settled(result)),
        })
    }

    /// The result, once settled.
    pub fn result(&self) -> Option<Settled> {
        match &*lock(&self.state) {
            State::Pending(_) => None,
            State::Settled(result) => Some(result.clone()),
        }
    }

    /// `FulfillPromise` / `RejectPromise`: one job per reaction, in subscription order.
    /// A promise settles once; later calls do nothing (a resolving function that was
    /// already used).
    pub fn settle(&self, result: Settled) {
        let reactions = {
            let mut state = lock(&self.state);
            let State::Pending(reactions) = &mut *state else {
                return;
            };
            let reactions = std::mem::take(reactions);
            *state = State::Settled(result.clone());
            reactions
        };
        for reaction in reactions {
            let result = result.clone();
            enqueue(Box::new(move || reaction(result)));
        }
    }

    /// `PerformPromiseThen(promise, onFulfilled, onRejected)`: `reaction` runs in a job of
    /// its own once the promise is settled (right away if it already is).
    pub fn then(&self, reaction: impl FnOnce(Settled) + Send + 'static) {
        let mut state = lock(&self.state);
        match &mut *state {
            State::Pending(reactions) => reactions.push(Box::new(reaction)),
            State::Settled(result) => {
                let result = result.clone();
                drop(state);
                enqueue(Box::new(move || reaction(result)));
            }
        }
    }
}

/// The `resolve` function of a promise's resolving functions: a promise is adopted
/// (`NewPromiseResolveThenableJob`, which subscribes to it a job later), anything else
/// fulfills. Promises are the only thenables a translated program can build.
pub fn resolve(promise: &Arc<Promise>, value: Value) {
    match value {
        Value::Promise(thenable) => {
            let promise = Arc::clone(promise);
            enqueue(Box::new(move || {
                thenable.then(move |result| promise.settle(result));
            }));
        }
        value => promise.settle(Ok(value)),
    }
}

/// `PromiseResolve(%Promise%, value)`: `Promise.resolve(value)`, and what `await` waits for.
pub fn to_promise(value: Value) -> Arc<Promise> {
    match value {
        Value::Promise(promise) => promise,
        value => Promise::settled(Ok(value)),
    }
}

/// `Promise.resolve(value)`
pub fn promise_resolve(value: Value) -> Value {
    Value::Promise(to_promise(value))
}

/// `Promise.all(iterable)` for an array (the frontend accepts array-typed arguments
/// only). Anything else rejects with V8's `TypeError`, as the call itself does not throw.
pub fn promise_all(iterable: &Value) -> Value {
    let items = match iterable {
        Value::Array(items) => items.borrow().clone(),
        other => {
            let what = match other {
                Value::Undefined => "undefined",
                Value::Null => "null",
                _ => "object",
            };
            let message =
                format!("{what} is not iterable (cannot read property Symbol(Symbol.iterator))");
            return Value::Promise(Promise::settled(Err(TypeError(message).into())));
        }
    };
    let result = Promise::pending();
    let shared = Arc::new(Mutex::new(AllState {
        values: vec![Value::Undefined; items.len()],
        remaining: 1,
    }));
    for (index, item) in items.into_iter().enumerate() {
        lock(&shared).remaining += 1;
        let (shared, result) = (Arc::clone(&shared), Arc::clone(&result));
        to_promise(item).then(move |settled| match settled {
            Ok(value) => {
                let done = {
                    let mut state = lock(&shared);
                    state.values[index] = value;
                    state.remaining -= 1;
                    (state.remaining == 0).then(|| state.values.clone())
                };
                if let Some(values) = done {
                    resolve(&result, Value::array(values));
                }
            }
            Err(thrown) => result.settle(Err(thrown)),
        });
    }
    let done = {
        let mut state = lock(&shared);
        state.remaining -= 1;
        (state.remaining == 0).then(|| state.values.clone())
    };
    if let Some(values) = done {
        resolve(&result, Value::array(values));
    }
    Value::Promise(result)
}

/// `Promise.allSettled(iterable)` for an array: every item resolved and subscribed to in
/// order, as `Promise.all`; the result holds `{ status: 'fulfilled', value }` or `{ status:
/// 'rejected', reason }` per item once all have settled. A reason is the thrown string
/// itself, else the caught error as a value (its `message`/`name`/`String()` read as a
/// caught error's are). A refusal of nest-ultrafast rejects the result instead: it must
/// reach the client.
pub fn promise_all_settled(iterable: &Value) -> Value {
    let items = match items_of(iterable) {
        Ok(items) => items,
        Err(rejected) => return rejected,
    };
    let result = Promise::pending();
    let shared = Arc::new(Mutex::new(AllState {
        values: vec![Value::Undefined; items.len()],
        remaining: 1,
    }));
    let finish = |shared: &Arc<Mutex<AllState>>, result: &Arc<Promise>| {
        let done = {
            let mut state = lock(shared);
            state.remaining -= 1;
            (state.remaining == 0).then(|| state.values.clone())
        };
        if let Some(values) = done {
            resolve(result, Value::array(values));
        }
    };
    for (index, item) in items.into_iter().enumerate() {
        lock(&shared).remaining += 1;
        let (shared, result) = (Arc::clone(&shared), Arc::clone(&result));
        to_promise(item).then(move |settled| {
            let entry = match settled {
                Ok(value) => {
                    Value::object(vec![("status", Value::str("fulfilled")), ("value", value)])
                }
                Err(thrown) if !thrown.catchable() => {
                    result.settle(Err(thrown));
                    return;
                }
                Err(Thrown::String(text)) => Value::object(vec![
                    ("status", Value::str("rejected")),
                    ("reason", Value::String(text)),
                ]),
                Err(thrown) => Value::object(vec![
                    ("status", Value::str("rejected")),
                    ("reason", crate::exception::caught(thrown)),
                ]),
            };
            lock(&shared).values[index] = entry;
            finish(&shared, &result);
        });
    }
    finish(&shared, &result);
    Value::Promise(result)
}

/// `Promise.race(iterable)` for an array: settles as the first item to settle (each is
/// resolved and subscribed to in order); an empty array never settles.
pub fn promise_race(iterable: &Value) -> Value {
    let items = match items_of(iterable) {
        Ok(items) => items,
        Err(rejected) => return rejected,
    };
    let result = Promise::pending();
    for item in items {
        let result = Arc::clone(&result);
        to_promise(item).then(move |settled| match settled {
            Ok(value) => resolve(&result, value),
            Err(thrown) => result.settle(Err(thrown)),
        });
    }
    Value::Promise(result)
}

/// The items of the array a combinator gets; a rejected promise with V8's `TypeError`
/// for anything else (the frontend accepts array-typed arguments only).
fn items_of(iterable: &Value) -> Result<Vec<Value>, Value> {
    match iterable {
        Value::Array(items) => Ok(items.borrow().clone()),
        other => {
            let what = match other {
                Value::Undefined => "undefined",
                Value::Null => "null",
                _ => "object",
            };
            let message =
                format!("{what} is not iterable (cannot read property Symbol(Symbol.iterator))");
            Err(Value::Promise(Promise::settled(Err(
                TypeError(message).into()
            ))))
        }
    }
}

struct AllState {
    values: Vec<Value>,
    remaining: usize,
}

type Body = Pin<Box<dyn Future<Output = Settled> + Send>>;

/// A running `async` function: its body (until it returns) and its promise.
struct Task {
    body: Mutex<Option<Body>>,
    promise: Arc<Promise>,
}

impl Task {
    /// Runs the body up to its next `await` (or its end).
    fn step(self: &Arc<Self>) {
        let waker = Waker::from(Arc::clone(self));
        let mut context = Context::from_waker(&waker);
        let mut body = lock(&self.body);
        let Some(future) = body.as_mut() else {
            return;
        };
        if let Poll::Ready(result) = future.as_mut().poll(&mut context) {
            *body = None;
            drop(body);
            match result {
                Ok(value) => resolve(&self.promise, value),
                Err(thrown) => self.promise.settle(Err(thrown)),
            }
        }
    }
}

impl Wake for Task {
    /// Called from the job of an awaited promise's reaction: the continuation runs.
    fn wake(self: Arc<Self>) {
        self.step();
    }

    fn wake_by_ref(self: &Arc<Self>) {
        self.step();
    }
}

/// Calls an `async` function whose body is `body`: runs it synchronously up to its
/// first `await` and returns its promise.
pub fn async_fn(body: impl Future<Output = Settled> + Send + 'static) -> Value {
    let promise = Promise::pending();
    let task = Arc::new(Task {
        body: Mutex::new(Some(Box::pin(body))),
        promise: Arc::clone(&promise),
    });
    crate::stack::room(|| task.step());
    Value::Promise(promise)
}

/// `await value` inside an [`async_fn`] body: `.await` it, then `?` the result.
pub fn await_value(value: Value) -> Await {
    Await {
        promise: Some(to_promise(value)),
        slot: Arc::new(Mutex::new(None)),
    }
}

/// The future of one `await`.
pub struct Await {
    promise: Option<Arc<Promise>>,
    slot: Arc<Mutex<Option<Settled>>>,
}

impl Future for Await {
    type Output = Settled;

    fn poll(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Settled> {
        if let Some(promise) = self.promise.take() {
            // Even a settled promise resumes in a job of its own.
            let slot = Arc::clone(&self.slot);
            let waker = context.waker().clone();
            promise.then(move |result| {
                *lock(&slot) = Some(result);
                waker.wake();
            });
            return Poll::Pending;
        }
        match lock(&self.slot).take() {
            Some(result) => Poll::Ready(result),
            None => Poll::Pending,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::js::{json, push};

    /// Runs `f` with the realm held and the queue drained afterwards.
    fn realm<T>(f: impl FnOnce() -> T) -> T {
        let _realm = crate::realm::enter();
        let out = f();
        run_microtasks();
        out
    }

    fn log_of(log: &Value) -> String {
        json::stringify(log).unwrap().unwrap().to_string_lossy()
    }

    fn note(log: &Value, text: &str) {
        push(log, "log.push", vec![Value::str(text)]).unwrap();
    }

    /// `async function step(name) { log.push(name + 1); await null; log.push(name + 2); }`
    fn step(log: &Value, name: &'static str) -> Value {
        let log = log.clone();
        async_fn(async move {
            note(&log, &format!("{name}1"));
            await_value(Value::Null).await?;
            note(&log, &format!("{name}2"));
            await_value(Value::Null).await?;
            note(&log, &format!("{name}3"));
            Ok(Value::str(name))
        })
    }

    #[test]
    fn async_functions_interleave_at_each_await() {
        // Node: a1 b1 sync a2 b2 a3 b3, then Promise.all with ["a","b"].
        let log = Value::array(vec![]);
        let all = realm(|| {
            let all = promise_all(&Value::array(vec![step(&log, "a"), step(&log, "b")]));
            note(&log, "sync");
            all
        });
        assert_eq!(log_of(&log), r#"["a1","b1","sync","a2","b2","a3","b3"]"#);
        let Value::Promise(all) = all else { panic!() };
        assert_eq!(log_of(&all.result().unwrap().unwrap()), r#"["a","b"]"#);
    }

    #[test]
    fn returning_a_promise_costs_two_more_jobs() {
        // async function outer() { return inner(); }, next to a chain of awaits: the
        // adoption takes two jobs before outer's own reaction job, and Node logs
        // ["x", "tick1", "tick2", "outer", "tick3"].
        let log = Value::array(vec![]);
        realm(|| {
            let inner = {
                let log = log.clone();
                async_fn(async move {
                    note(&log, "x");
                    Ok(Value::Number(1.0))
                })
            };
            let outer = async_fn(async move { Ok(inner) });
            let l = log.clone();
            to_promise(outer).then(move |_| note(&l, "outer"));
            let l = log.clone();
            async_fn(async move {
                await_value(Value::Null).await?;
                note(&l, "tick1");
                await_value(Value::Null).await?;
                note(&l, "tick2");
                await_value(Value::Null).await?;
                note(&l, "tick3");
                Ok(Value::Undefined)
            });
        });
        assert_eq!(log_of(&log), r#"["x","tick1","tick2","outer","tick3"]"#);
    }

    #[test]
    fn rejections_propagate_through_await_and_all() {
        let failing = || {
            async_fn(async {
                await_value(Value::Null).await?;
                Err(Thrown::builtin(404, "Not Found", &[Value::str("gone")]))
            })
        };
        let result = realm(|| {
            async_fn(async move {
                let value = await_value(promise_all(&Value::array(vec![
                    Value::Number(1.0),
                    failing(),
                ])))
                .await?;
                Ok(value)
            })
        });
        let Value::Promise(result) = result else {
            panic!()
        };
        assert_eq!(
            result.result().unwrap().unwrap_err().describe(),
            r#"404 {"message":"gone","error":"Not Found","statusCode":404}"#
        );
    }

    #[test]
    fn promise_resolve_keeps_a_promise_and_all_of_nothing_is_settled() {
        realm(|| {
            let p = Promise::settled(Ok(Value::Number(1.0)));
            let Value::Promise(same) = promise_resolve(Value::Promise(Arc::clone(&p))) else {
                panic!()
            };
            assert!(Arc::ptr_eq(&p, &same));
            let Value::Promise(empty) = promise_all(&Value::array(vec![])) else {
                panic!()
            };
            assert_eq!(log_of(&empty.result().unwrap().unwrap()), "[]");
            let Value::Promise(bad) = promise_all(&Value::Undefined) else {
                panic!()
            };
            assert!(matches!(bad.result(), Some(Err(Thrown::Error(_)))));
        });
    }
}
