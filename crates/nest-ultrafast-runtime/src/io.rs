//! Real I/O: work translated code waits for outside the realm, on the process's one
//! tokio runtime (the one the HTTP server runs on).
//!
//! A database query is the first such wait besides timers ([`crate::js::timers`]). Its
//! network part runs as a task on the runtime, without the realm; when it is done, its
//! completion runs as one event-loop callback: on a blocking thread it takes the realm,
//! turns the result into JavaScript values, settles the promise and drains the microtask
//! queue, as a socket's `data` callback does on Node's event loop. Work starts in the order
//! it was asked for, and completions run in the order the work ended ([`spawn`]): code
//! that starts several queries at once sees the order it sees in Node. Meanwhile other
//! requests run. [`pending`] says whether such a callback is still to come, so a
//! handler's promise that is still pending is waited for ([`crate::dispatch`]), and the
//! container's startup and shutdown hooks wait for theirs ([`wait`]).

use std::{
    collections::VecDeque,
    future::Future,
    pin::pin,
    sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError},
    task::{Context, Poll, Waker},
    time::Duration,
};

use crate::{
    js::{
        promise::{Promise, run_microtasks},
        timers,
    },
    log::{self, RequestLog},
};

static RUNTIME: OnceLock<tokio::runtime::Runtime> = OnceLock::new();

/// I/O started whose completion callback has not run yet.
static PENDING: Mutex<usize> = Mutex::new(0);
static DONE: Condvar = Condvar::new();

type Completion = Box<dyn FnOnce() + Send>;

/// The completions of work that ended, in that order, until each one runs.
static ENDED: Mutex<VecDeque<Completion>> = Mutex::new(VecDeque::new());

fn ended() -> MutexGuard<'static, VecDeque<Completion>> {
    ENDED.lock().unwrap_or_else(PoisonError::into_inner)
}

fn pending_count() -> MutexGuard<'static, usize> {
    PENDING.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The process's tokio runtime (multi-threaded), created on first use.
pub fn runtime() -> &'static tokio::runtime::Runtime {
    RUNTIME.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .thread_stack_size(crate::stack::SIZE)
            .on_thread_start(crate::stack::sized)
            .build()
            .expect("the tokio runtime starts")
    })
}

/// Runs `future` to its end from synchronous code (the container at startup), inside or
/// outside the runtime.
pub fn block_on<F: Future>(future: F) -> F::Output {
    match tokio::runtime::Handle::try_current() {
        Ok(handle) => tokio::task::block_in_place(|| handle.block_on(future)),
        Err(_) => runtime().block_on(future),
    }
}

/// Starts `work` on the runtime; once it is done, `complete` runs with its output as one
/// event-loop callback (realm held, then the microtask queue), as part of the request
/// that started it ([`crate::log`]).
///
/// `work` runs up to its first wait before this returns. Left to the runtime's threads,
/// two queries started one after the other could take the pool's connection, or a
/// transaction's, in either order; Node queues them in the order of the calls. For the
/// same reason the completions run in the order the work ended, not in the order in
/// which threads get the realm.
pub fn spawn<T: Send + 'static>(
    work: impl Future<Output = T> + Send + 'static,
    complete: impl FnOnce(T) + Send + 'static,
) {
    *pending_count() += 1;
    let request_log: Option<Arc<dyn RequestLog>> = log::current();
    let mut work = Box::pin(work);
    let started = {
        let _runtime = runtime().enter();
        // Unconstrained: a task that used up its cooperative budget would be sent away
        // before it is in the queue it waits in. The task below polls again with a waker.
        pin!(tokio::task::unconstrained(work.as_mut()))
            .poll(&mut Context::from_waker(Waker::noop()))
    };
    runtime().spawn(async move {
        let output = match started {
            Poll::Ready(output) => output,
            Poll::Pending => work.await,
        };
        ended().push_back(Box::new(move || {
            let _scope = log::scope(request_log);
            complete(output);
            run_microtasks();
        }));
        let _ = tokio::task::spawn_blocking(|| {
            {
                let _realm = crate::realm::enter();
                // The one that ended first: not always the one this thread was started for.
                let completion = ended().pop_front();
                if let Some(completion) = completion {
                    completion();
                }
            }
            *pending_count() -= 1;
            DONE.notify_all();
        })
        .await;
    });
}

/// Whether some I/O's completion callback is still to come: what can still settle a
/// pending promise besides a timer.
pub fn pending() -> bool {
    *pending_count() > 0
}

/// Whether anything can still settle a pending promise: I/O or a timer.
pub fn anything_pending() -> bool {
    pending() || timers::pending()
}

/// Waits, without the realm, until `promise` has settled, nothing can settle it any more
/// or the process ends ([`crate::boot::exiting`]); the realm is held again when this
/// returns. `_realm` is the caller's hold of it (the thread may hold it more than once:
/// [`crate::realm::released`]).
pub fn wait(promise: &Arc<Promise>, _realm: &mut Option<crate::realm::Guard>) {
    while promise.result().is_none() && anything_pending() && crate::boot::exiting().is_none() {
        crate::realm::released(|| {
            let sleep = || {
                let count = pending_count();
                if *count > 0 {
                    let _ = DONE
                        .wait_timeout(count, Duration::from_millis(5))
                        .unwrap_or_else(PoisonError::into_inner);
                } else {
                    drop(count);
                    std::thread::sleep(Duration::from_millis(1));
                }
            };
            if tokio::runtime::Handle::try_current().is_ok() {
                tokio::task::block_in_place(sleep);
            } else {
                sleep();
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Queries started one after the other wait for one connection in that order, and what
    /// follows each of them runs in the order they ended. (Threads rarely overtake each
    /// other here even without the queue of completions: difftest's `orm-prisma-tx`, whose
    /// `Promise.all` cases then fail in some runs, is its check.)
    #[test]
    fn work_starts_and_completes_in_order() {
        const COUNT: usize = 200;
        let connection = Arc::new(tokio::sync::Mutex::new(()));
        let sent = Arc::new(Mutex::new(Vec::new()));
        let completed = Arc::new(Mutex::new(Vec::new()));
        let (done, all) = std::sync::mpsc::channel();
        for i in 0..COUNT {
            let (connection, sent) = (Arc::clone(&connection), Arc::clone(&sent));
            let (completed, done) = (Arc::clone(&completed), done.clone());
            spawn(
                async move {
                    let _held = connection.lock().await;
                    sent.lock().unwrap().push(i);
                    // The round trip to the server.
                    tokio::time::sleep(Duration::from_millis(1)).await;
                },
                move |()| {
                    completed.lock().unwrap().push(i);
                    let _ = done.send(());
                },
            );
        }
        for _ in 0..COUNT {
            all.recv_timeout(Duration::from_secs(20)).unwrap();
        }
        let expected: Vec<usize> = (0..COUNT).collect();
        assert_eq!(*sent.lock().unwrap(), expected);
        assert_eq!(*completed.lock().unwrap(), expected);
    }
}
