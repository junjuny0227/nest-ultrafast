//! Timers of this module: thousands of clients each have a few, which hardly ever fire, so
//! starting and clearing one costs the logarithm of their number
//! ([`crate::js::timers`] looks at all of them, and has few).

use std::{
    collections::BTreeMap,
    sync::{Mutex, MutexGuard, Once, PoisonError},
    time::Duration,
};

use tokio::{sync::Notify, time::Instant};

use crate::{js::run_microtasks, realm};

type Callback = Box<dyn FnOnce() + Send>;

/// When it is due, and in which order timers were started.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Timer(Instant, u64);

struct Timers {
    waiting: BTreeMap<Timer, Callback>,
    started: u64,
}

static TIMERS: Mutex<Timers> = Mutex::new(Timers {
    waiting: BTreeMap::new(),
    started: 0,
});
/// There is an earlier timer to wait for.
static EARLIER: Notify = Notify::const_new();
static DRIVER: Once = Once::new();

fn timers() -> MutexGuard<'static, Timers> {
    TIMERS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// `setTimeout(callback, ms)`: the callback has a turn of its own.
pub(super) fn set(ms: f64, callback: impl FnOnce() + Send + 'static) -> Timer {
    DRIVER.call_once(|| {
        crate::io::runtime().spawn(drive());
    });
    // Node's timers take whole milliseconds, 1 for what is none.
    let ms = if (1.0..=2_147_483_647.0).contains(&ms) {
        ms.trunc() as u64
    } else {
        1
    };
    let due = Instant::now() + Duration::from_millis(ms);
    let mut timers = timers();
    timers.started += 1;
    let timer = Timer(due, timers.started);
    let earliest = timers.waiting.first_key_value().map(|(first, _)| *first);
    timers.waiting.insert(timer, Box::new(callback));
    drop(timers);
    if earliest.is_none_or(|earliest| timer < earliest) {
        EARLIER.notify_one();
    }
    timer
}

/// `clearTimeout(timer)`
pub(super) fn clear(timer: Option<Timer>) {
    if let Some(timer) = timer {
        // Dropped without the lock: it may hold the last of a client.
        let callback = timers().waiting.remove(&timer);
        drop(callback);
    }
}

async fn drive() {
    loop {
        let earliest = timers().waiting.first_key_value().map(|(first, _)| *first);
        match earliest {
            None => EARLIER.notified().await,
            Some(Timer(due, _)) if due > Instant::now() => {
                tokio::select! {
                    () = EARLIER.notified() => {}
                    () = tokio::time::sleep_until(due) => {}
                }
            }
            Some(_) => {
                fire();
                tokio::task::yield_now().await;
            }
        }
    }
}

/// Runs the first timer that is due. Taken with the realm held: the code that holds it may
/// clear the timer.
fn fire() {
    let _realm = realm::enter();
    let callback = {
        let mut timers = timers();
        match timers.waiting.first_entry() {
            Some(first) if first.key().0 <= Instant::now() => Some(first.remove()),
            _ => None,
        }
    };
    if let Some(callback) = callback {
        callback();
        run_microtasks();
    }
}
