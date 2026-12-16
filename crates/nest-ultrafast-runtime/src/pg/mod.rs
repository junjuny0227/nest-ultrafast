//! A PostgreSQL client that behaves like node-pg 8.23.1 (`pg`), the driver TypeORM's
//! postgres driver runs on: what it sends over the wire, how it reads the replies, and
//! how its pool hands out connections.
//!
//! - **Wire** ([`wire`]): protocol 3.0 over TCP (no TLS: a TLS option is refused before
//!   anything connects). The startup message has `user`, `database` and node-pg's
//!   `client_encoding` `UTF8`; authentication is trust, cleartext, MD5 or SCRAM-SHA-256
//!   (node-pg's `sasl.js`: an 18-byte client nonce, `n,,n=*,r=`). A query without
//!   parameters (no values, an empty list, or empty text) is one simple `Query`; with
//!   values it is node-pg's extended sequence `Parse` (unnamed, no parameter types),
//!   `Bind` (each value in text format, a `Buffer` in binary, `null`/`undefined` as
//!   NULL; results in text), `Describe` portal, `Execute` (no row limit), `Sync`.
//! - **Values** ([`types`]): results in text format turned into JavaScript values by
//!   pg-types 2.2.0's default parsers, and parameters prepared by node-pg's
//!   `prepareValue`.
//! - **Pool** ([`Pool`]): pg-pool 3.x: connections opened lazily up to `max` (10), the
//!   most recently released idle connection reused first, an idle connection closed
//!   (`Terminate`) after `idleTimeoutMillis` (10 s), `end()` closing every idle one.

pub mod types;
pub mod wire;

use std::{
    collections::VecDeque,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use tokio::sync::oneshot;

pub use wire::{Connection, DbError, Param, QueryError, Results};

/// pg-pool's default `idleTimeoutMillis`.
const IDLE_TIMEOUT: Duration = Duration::from_millis(10_000);
/// pg-pool's default `max`.
const MAX: usize = 10;

/// Where and as whom to connect: node-pg's `ConnectionParameters` after defaults.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    pub host: String,
    pub port: u16,
    pub user: String,
    /// `None`: no password (node-pg would then look in `PGPASSWORD`/`~/.pgpass`, which
    /// is refused when the server asks for one).
    pub password: Option<String>,
    pub database: String,
}

struct Idle {
    connection: Connection,
    /// Which release this is: an idle timer closes the connection only if it is still
    /// idle from the same release.
    released: u64,
}

struct State {
    idle: Vec<Idle>,
    /// Connections open or opening (idle or in use).
    count: usize,
    waiting: VecDeque<oneshot::Sender<Result<Connection, QueryError>>>,
    releases: u64,
    ended: bool,
}

/// A pool of connections (`new pg.Pool(options)`).
pub struct Pool {
    config: Config,
    /// node-pg's `max` option.
    max: usize,
    state: Mutex<State>,
}

impl Pool {
    pub fn new(config: Config) -> Arc<Pool> {
        Pool::with_max(config, MAX)
    }

    /// `new pg.Pool({ ...options, max })`.
    pub fn with_max(config: Config, max: usize) -> Arc<Pool> {
        Arc::new(Pool {
            config,
            max,
            state: Mutex::new(State {
                idle: Vec::new(),
                count: 0,
                waiting: VecDeque::new(),
                releases: 0,
                ended: false,
            }),
        })
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// `pool.connect()`: an idle connection (the last released), a new one while fewer
    /// than `max` are open, or the next one released.
    pub async fn connect(self: &Arc<Self>) -> Result<Connection, QueryError> {
        let receive = {
            let mut state = self.state();
            if state.ended {
                return Err(QueryError::Io(
                    "Cannot use a pool after calling end on the pool".to_owned(),
                ));
            }
            if let Some(idle) = state.idle.pop() {
                return Ok(idle.connection);
            }
            if state.count < self.max {
                state.count += 1;
                None
            } else {
                let (send, receive) = oneshot::channel();
                state.waiting.push_back(send);
                Some(receive)
            }
        };
        match receive {
            Some(receive) => receive
                .await
                .unwrap_or_else(|_| Err(QueryError::Io("the pool was ended".to_owned()))),
            None => match Connection::open(&self.config).await {
                Ok(connection) => Ok(connection),
                Err(error) => {
                    self.state().count -= 1;
                    Err(error)
                }
            },
        }
    }

    /// `client.release()`: to a waiting `connect()`, else idle until the idle timeout.
    /// A connection whose protocol state is unknown after an I/O error is dropped.
    pub fn release(self: &Arc<Self>, connection: Connection, broken: bool) {
        if broken {
            return self.destroy(connection, false);
        }
        let mut state = self.state();
        if state.ended {
            state.count -= 1;
            drop(state);
            crate::io::runtime().spawn(connection.terminate());
            return;
        }
        let mut connection = connection;
        while let Some(waiter) = state.waiting.pop_front() {
            match waiter.send(Ok(connection)) {
                Ok(()) => return,
                Err(Ok(back)) => connection = back,
                Err(Err(_)) => unreachable!("only connections are sent"),
            }
        }
        state.releases += 1;
        let released = state.releases;
        state.idle.push(Idle {
            connection,
            released,
        });
        drop(state);
        let pool = Arc::clone(self);
        crate::io::runtime().spawn(async move {
            tokio::time::sleep(IDLE_TIMEOUT).await;
            let closing = {
                let mut state = pool.state();
                match state.idle.iter().position(|idle| idle.released == released) {
                    Some(index) => {
                        state.count -= 1;
                        Some(state.idle.remove(index).connection)
                    }
                    None => None,
                }
            };
            if let Some(connection) = closing {
                connection.terminate().await;
            }
        });
    }

    /// `client.release(error)`: the connection leaves the pool (closed with `Terminate`
    /// when it still `works`), and a waiting `connect()` gets a new one (pg-pool's
    /// `_remove()` and `_pulseQueue()`).
    pub fn destroy(self: &Arc<Self>, connection: Connection, works: bool) {
        let waiter = {
            let mut state = self.state();
            state.count -= 1;
            let waiter = if state.ended {
                None
            } else {
                state.waiting.pop_front()
            };
            if waiter.is_some() {
                state.count += 1;
            }
            waiter
        };
        if works {
            crate::io::runtime().spawn(connection.terminate());
        }
        if let Some(waiter) = waiter {
            let pool = Arc::clone(self);
            crate::io::runtime().spawn(async move {
                let opened = Connection::open(&pool.config).await;
                if opened.is_err() {
                    pool.state().count -= 1;
                }
                let _ = waiter.send(opened);
            });
        }
    }

    /// `pool.end()`: every idle connection is closed (`Terminate`), and the pool takes
    /// no more `connect()`s.
    pub async fn end(self: &Arc<Self>) {
        let idle: Vec<Idle> = {
            let mut state = self.state();
            state.ended = true;
            state.count -= state.idle.len();
            std::mem::take(&mut state.idle)
        };
        for idle in idle {
            idle.connection.terminate().await;
        }
    }
}
