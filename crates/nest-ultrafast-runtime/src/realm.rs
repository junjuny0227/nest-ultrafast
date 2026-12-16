//! The realm lock: JavaScript code runs on one thread at a time, as on Node's event loop.
//!
//! Node runs every request's handler on one thread. Each event-loop callback (the end
//! of a request's body, for example) runs its JavaScript and then every microtask that
//! JavaScript queued, `await` continuations included, until the queue is empty; only
//! then does the next callback, which may be another request, start. A translated
//! handler waits for no I/O (everything it can `await` settles through microtasks), so
//! its whole run, every `await` included, is one such callback: another request's code
//! never runs in between. Services are shared and stateful, so that is observable:
//! `const n = this.count; await x; this.count = n + 1` in two concurrent requests never
//! loses an update in Node.
//!
//! nest-ultrafast keeps HTTP parsing, body parsing and routing parallel, and takes this
//! one lock for what Node would run as one callback: the handler, from the pipes through
//! the microtask queue ([`crate::js::run_microtasks`]) to the serialization of its
//! result (`res.json`), and the lifecycle hooks at startup. The microtask queue is
//! empty whenever the lock is free. Once translated code can wait for real I/O, the
//! lock has to be released where Node's event loop would run other callbacks: while
//! that I/O is pending, not at every `await`.

use std::{
    cell::RefCell,
    marker::PhantomData,
    sync::{Mutex, MutexGuard, PoisonError},
};

static REALM: Mutex<()> = Mutex::new(());

thread_local! {
    /// How many [`Guard`]s this thread holds, and the lock while it holds any. The
    /// bootstrap's code holds the realm while it runs, and `NestFactory.create()` and
    /// `app.listen()` inside it create instances and run hooks, which enter it again.
    static HELD: RefCell<(usize, Option<MutexGuard<'static, ()>>)> = const { RefCell::new((0, None)) };
}

/// A hold of the realm; the lock is released when the thread's last one is dropped.
pub struct Guard {
    _thread: PhantomData<*const ()>,
}

/// Holds the realm until the guard is dropped. A thread that already holds it holds it
/// once more. A panic while holding it (a bug in nest-ultrafast, never a JavaScript
/// exception) does not poison it for later requests.
pub fn enter() -> Guard {
    HELD.with(|held| {
        let mut held = held.borrow_mut();
        if held.0 == 0 {
            held.1 = Some(REALM.lock().unwrap_or_else(PoisonError::into_inner));
        }
        held.0 += 1;
    });
    Guard {
        _thread: PhantomData,
    }
}

impl Drop for Guard {
    fn drop(&mut self) {
        HELD.with(|held| {
            let mut held = held.borrow_mut();
            held.0 -= 1;
            if held.0 == 0 {
                held.1 = None;
            }
        });
    }
}

/// Runs `f` with the realm free, however often this thread holds it, and holds it again
/// afterwards: what Node's event loop does while the code that runs waits for I/O.
pub fn released<T>(f: impl FnOnce() -> T) -> T {
    let saved = HELD.with(|held| held.borrow_mut().1.take());
    let out = f();
    if saved.is_some() {
        drop(saved);
        let lock = REALM.lock().unwrap_or_else(PoisonError::into_inner);
        HELD.with(|held| held.borrow_mut().1 = Some(lock));
    }
    out
}
