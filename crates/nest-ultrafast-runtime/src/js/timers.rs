//! Node's timers, as far as translated code can use them: the promise of
//! `new Promise((resolve) => setTimeout(resolve, ms))`, and the callback timers of
//! package support (`setTimeout(callback, ms)`, `setInterval(callback, ms)`,
//! `clearTimeout()`/`clearInterval()`, `unref()`: @nestjs/schedule's jobs, [`callback`]).
//!
//! A timer is real waiting, the first thing a translated program can wait for. While
//! it is pending, Node's event loop runs other callbacks (other requests); when it
//! expires, its callback runs as a callback of its own, followed by the microtask
//! queue. So the timer is kept here, outside the realm, and one driver thread runs
//! each expired timer's callback with the realm held ([`crate::realm`]), then drains
//! the microtask queue: exactly one event-loop callback. Meanwhile the realm is free
//! for other requests (the dispatcher waits for the handler's promise without
//! holding it).
//!
//! Node's rules, from `lib/internal/timers.js`:
//!
//! - the delay is `after * 1`; anything that is not between 1 and 2^31 - 1 (`NaN`,
//!   `0`, negative, too large) becomes 1 ms (Node prints a warning on stderr for some
//!   of them, which is not reproduced);
//! - a timer fires once at least its delay has passed; timers that are due fire in
//!   the order they expire, and timers with the same expiry in the order they were
//!   created;
//! - each callback is followed by the microtask queue (`processTicksAndRejections`);
//! - an interval is due again `repeat` after the moment its list was processed (libuv's
//!   `now` before the callback runs), and its id stays the same, so clearing it in its
//!   own callback stops it;
//! - an `unref()`ed timer does not keep anything waiting ([`pending`]).
//!
//! A callback timer runs under no request: its callback belongs to none
//! ([`crate::log::scope`] `None`).

use std::{
    sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError},
    time::{Duration, Instant},
};

use tokio::sync::Notify;

use super::{
    TypeError, Value,
    promise::{Promise, run_microtasks},
};
use crate::log::{self, RequestLog};

/// `TIMEOUT_MAX` of Node's timers: 2^31 - 1.
const TIMEOUT_MAX: f64 = 2_147_483_647.0;

/// A callback of a callback timer ([`callback`]).
pub type Callback = Arc<dyn Fn() + Send + Sync>;

/// What a timer does when it fires.
#[derive(Clone)]
enum Fire {
    /// Fulfils the promise with `undefined`.
    Promise(Arc<Promise>),
    /// Calls a callback of package support.
    Callback(Callback),
}

struct Timer {
    due: Instant,
    /// Creation order, for timers that expire at the same time (an interval gets a new
    /// one each time it is re-armed, as Node appends it to its list again).
    seq: u64,
    /// What `clearTimeout()` names it by (an interval keeps it).
    id: u64,
    fire: Fire,
    /// `setInterval`'s delay.
    repeat: Option<Duration>,
    /// `unref()`: it keeps nothing waiting.
    unref: bool,
    /// The log of the request that scheduled it: its callback runs as part of that
    /// request ([`crate::log`]).
    log: Option<Arc<dyn RequestLog>>,
}

struct Queue {
    timers: Vec<Timer>,
    seq: u64,
    /// Timers taken out of the queue whose callback has not run yet: their ids, and
    /// whether each is ref'd.
    firing: Vec<(u64, bool)>,
    /// Intervals cleared while their callback ran: not re-armed.
    cleared: Vec<u64>,
}

static QUEUE: Mutex<Queue> = Mutex::new(Queue {
    timers: Vec::new(),
    seq: 0,
    firing: Vec::new(),
    cleared: Vec::new(),
});
/// Wakes the driver when the queue changed (a permit is kept when it is not waiting).
static WAKE: OnceLock<Notify> = OnceLock::new();
static DRIVER: OnceLock<()> = OnceLock::new();

fn wake() {
    WAKE.get_or_init(Notify::new).notify_one();
}

fn lock() -> MutexGuard<'static, Queue> {
    QUEUE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The delay Node uses for `setTimeout(callback, after)`, in milliseconds.
pub fn timeout_ms(after: &Value) -> Result<f64, TypeError> {
    // `after *= 1`
    let after = after.to_number()?;
    Ok(if (1.0..=TIMEOUT_MAX).contains(&after) {
        after
    } else {
        1.0
    })
}

/// `new Promise((resolve) => setTimeout(resolve, after))`: a promise that is fulfilled
/// with `undefined` by a timer callback once `after` milliseconds have passed.
pub fn delay(after: &Value) -> Result<Value, TypeError> {
    let ms = timeout_ms(after)?;
    let promise = Promise::pending();
    schedule(Duration::from_secs_f64(ms / 1000.0), Arc::clone(&promise));
    Ok(Value::Promise(promise))
}

/// A timer of a package's runtime support (Prisma's transaction timeout, an `unref()`ed
/// `setTimeout`): its promise is fulfilled once `ms` milliseconds have passed, unless
/// [`cancel`] took it back first (`clearTimeout`). Returns the promise and the timer's id.
pub fn timer(ms: f64) -> (Arc<Promise>, u64) {
    let promise = Promise::pending();
    let seq = schedule(Duration::from_secs_f64(ms / 1000.0), Arc::clone(&promise));
    (promise, seq)
}

/// `clearTimeout()`/`clearInterval()` of a timer: it never fires (again).
pub fn cancel(id: u64) {
    let mut queue = lock();
    queue.timers.retain(|timer| timer.id != id);
    if queue.firing.iter().any(|(firing, _)| *firing == id) {
        queue.cleared.push(id);
    }
    drop(queue);
    wake();
}

/// `setTimeout(callback, ms)` (`repeat: false`) or `setInterval(callback, ms)` of package
/// support, `ms` as [`timeout_ms`] made it, `unref()`ed when `unref`: returns its id for
/// [`cancel`]. The callback runs on the timer thread with the realm held, under no
/// request, followed by the microtask queue.
pub fn callback(ms: f64, repeat: bool, unref: bool, callback: Callback) -> u64 {
    let delay = Duration::from_secs_f64(ms / 1000.0);
    push(
        delay,
        Fire::Callback(callback),
        repeat.then_some(delay),
        unref,
        None,
    )
}

fn schedule(delay: Duration, promise: Arc<Promise>) -> u64 {
    push(delay, Fire::Promise(promise), None, false, log::current())
}

fn push(
    delay: Duration,
    fire: Fire,
    repeat: Option<Duration>,
    unref: bool,
    log: Option<Arc<dyn RequestLog>>,
) -> u64 {
    DRIVER.get_or_init(|| {
        std::thread::Builder::new()
            .name("nest-ultrafast-timers".to_owned())
            .spawn(drive)
            .expect("the timer thread starts");
    });
    let mut queue = lock();
    queue.seq += 1;
    let seq = queue.seq;
    queue.timers.push(Timer {
        due: Instant::now() + delay,
        seq,
        id: seq,
        fire,
        repeat,
        unref,
        log,
    });
    wake();
    seq
}

/// Whether a timer that is not `unref()`ed is waiting to fire: what can still settle a
/// pending promise.
pub fn pending() -> bool {
    let queue = lock();
    queue.timers.iter().any(|timer| !timer.unref) || queue.firing.iter().any(|(_, r)| *r)
}

/// The index of the timer that fires next.
fn next(queue: &Queue) -> Option<usize> {
    queue
        .timers
        .iter()
        .enumerate()
        .min_by_key(|(_, timer)| (timer.due, timer.seq))
        .map(|(index, _)| index)
}

/// The driver thread: waits for the next timer, then runs its callback (the promise's
/// `resolve()`) and the microtask queue with the realm held.
///
/// It waits on a timer of its own small tokio runtime (kqueue/epoll with a timeout, as
/// libuv waits), not on a condition variable's timed wait: macOS coalesces those of a
/// background process by tens of milliseconds (a 10 ms wait took about 75 ms where
/// Node's took 10 to 13), which an interval of a few milliseconds shows.
fn drive() {
    // With the I/O driver enabled, the runtime parks in kqueue/epoll; with the timer
    // driver alone it would park on a condition variable again.
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("the timer thread's runtime starts");
    let notify = WAKE.get_or_init(Notify::new);
    loop {
        let timer = loop {
            let wait = {
                let mut queue = lock();
                let now = Instant::now();
                match next(&queue) {
                    None => None,
                    Some(index) if queue.timers[index].due <= now => {
                        let timer = queue.timers.remove(index);
                        queue.firing.push((timer.id, !timer.unref));
                        break (timer, now);
                    }
                    Some(index) => Some(queue.timers[index].due),
                }
            };
            runtime.block_on(async {
                match wait {
                    None => notify.notified().await,
                    Some(due) => {
                        tokio::select! {
                            () = notify.notified() => {}
                            () = tokio::time::sleep_until(due.into()) => {}
                        }
                    }
                }
            });
        };
        let (timer, now) = timer;
        {
            let _realm = crate::realm::enter();
            let _scope = log::scope(timer.log.clone());
            match &timer.fire {
                Fire::Promise(promise) => promise.settle(Ok(Value::Undefined)),
                Fire::Callback(callback) => callback(),
            }
            run_microtasks();
        }
        let mut queue = lock();
        if let Some(at) = queue.firing.iter().position(|(id, _)| *id == timer.id) {
            queue.firing.remove(at);
        }
        let cleared = queue.cleared.iter().position(|id| *id == timer.id);
        if let Some(at) = cleared {
            queue.cleared.remove(at);
        } else if let Some(repeat) = timer.repeat {
            queue.seq += 1;
            let seq = queue.seq;
            queue.timers.push(Timer {
                due: now + repeat,
                seq,
                ..timer
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::js::{json, push};

    #[test]
    fn intervals_repeat_until_cleared_and_unref_timers_keep_nothing_waiting() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        // Counts and order, not wall time: under load a thread's sleep and the timer
        // thread both run late, so the test waits for what must happen (with a generous
        // deadline) and checks only what cannot depend on the machine's speed.
        let wait_for = |done: &dyn Fn() -> bool| {
            let deadline = Instant::now() + Duration::from_secs(20);
            while !done() {
                assert!(Instant::now() < deadline, "timed out");
                std::thread::sleep(Duration::from_millis(5));
            }
        };
        let count = Arc::new(AtomicUsize::new(0));
        let counted = Arc::clone(&count);
        let started = Instant::now();
        let id = callback(
            10.0,
            true,
            false,
            Arc::new(move || {
                counted.fetch_add(1, Ordering::SeqCst);
            }),
        );
        // It repeats ...
        wait_for(&|| count.load(Ordering::SeqCst) >= 10);
        cancel(id);
        // A run already under way when it was cleared still counts.
        wait_for(&|| !lock().firing.iter().any(|(firing, _)| *firing == id));
        let ticks = count.load(Ordering::SeqCst);
        // ... and never faster than its delay (each run is re-armed `delay` after it).
        let most = started.elapsed().as_millis() as usize / 10 + 1;
        assert!(
            ticks <= most,
            "{ticks} ticks of a 10 ms interval in {:?}",
            started.elapsed()
        );
        // A cleared interval stops: nothing in the next 50 ms (5 more delays).
        std::thread::sleep(Duration::from_millis(50));
        assert_eq!(
            count.load(Ordering::SeqCst),
            ticks,
            "a cleared interval stops"
        );
        // An interval that clears itself in its own callback is not re-armed.
        let own = Arc::new(Mutex::new((0usize, 0u64)));
        let inner = Arc::clone(&own);
        {
            // Held until the id is known: a first run that comes sooner waits for it.
            let mut guard = own.lock().unwrap();
            guard.1 = callback(
                5.0,
                true,
                false,
                Arc::new(move || {
                    let mut own = inner.lock().unwrap();
                    own.0 += 1;
                    cancel(own.1);
                }),
            );
        }
        wait_for(&|| own.lock().unwrap().0 >= 1);
        std::thread::sleep(Duration::from_millis(50));
        assert_eq!(own.lock().unwrap().0, 1);
        let unref = callback(60_000.0, false, true, Arc::new(|| {}));
        assert!(lock().timers.iter().any(|t| t.id == unref && t.unref));
        cancel(unref);
    }

    #[test]
    fn delays_are_coerced_as_node_does() {
        let ms = |v: Value| timeout_ms(&v).unwrap();
        assert_eq!(ms(Value::Number(3000.0)), 3000.0);
        assert_eq!(ms(Value::Number(1.5)), 1.5);
        assert_eq!(ms(Value::str("20")), 20.0);
        for one in [
            Value::Number(0.0),
            Value::Number(-5.0),
            Value::Number(f64::NAN),
            Value::Undefined,
            Value::str("x"),
            Value::Number(2_147_483_648.0),
        ] {
            assert_eq!(ms(one), 1.0);
        }
    }

    #[test]
    fn timers_fire_in_expiry_then_creation_order_each_with_its_microtasks() {
        let log = Value::array(vec![]);
        let done = {
            let _realm = crate::realm::enter();
            let mut last = None;
            // Created in this order: b (30 ms), a1 and a2 (10 ms each).
            for (name, ms) in [("b", 30.0), ("a1", 10.0), ("a2", 10.0)] {
                let Value::Promise(promise) = delay(&Value::Number(ms)).unwrap() else {
                    panic!()
                };
                let log = log.clone();
                promise.then(move |_| {
                    push(&log, "log.push", vec![Value::str(name)]).unwrap();
                });
                last = Some(promise);
            }
            last.unwrap()
        };
        let started = Instant::now();
        while started.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(5));
            let _realm = crate::realm::enter();
            if json::stringify(&log)
                .unwrap()
                .unwrap()
                .to_string_lossy()
                .contains('b')
            {
                break;
            }
        }
        assert!(done.result().is_some());
        let _realm = crate::realm::enter();
        assert_eq!(
            json::stringify(&log).unwrap().unwrap().to_string_lossy(),
            r#"["a1","a2","b"]"#
        );
    }
}
