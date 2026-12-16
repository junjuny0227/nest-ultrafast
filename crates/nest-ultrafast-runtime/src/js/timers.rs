//! Node's timers, as far as translated code can use them: the promise of
//! `new Promise((resolve) => setTimeout(resolve, ms))`.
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
//! - each callback is followed by the microtask queue (`processTicksAndRejections`).

use std::{
    sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError},
    time::{Duration, Instant},
};

use super::{
    TypeError, Value,
    promise::{Promise, run_microtasks},
};
use crate::log::{self, RequestLog};

/// `TIMEOUT_MAX` of Node's timers: 2^31 - 1.
const TIMEOUT_MAX: f64 = 2_147_483_647.0;

struct Timer {
    due: Instant,
    /// Creation order, for timers that expire at the same time.
    seq: u64,
    promise: Arc<Promise>,
    /// The log of the request that scheduled it: its callback runs as part of that
    /// request ([`crate::log`]).
    log: Option<Arc<dyn RequestLog>>,
}

struct Queue {
    timers: Vec<Timer>,
    seq: u64,
    /// Timers taken out of the queue whose callback has not run yet.
    firing: usize,
}

static QUEUE: Mutex<Queue> = Mutex::new(Queue {
    timers: Vec::new(),
    seq: 0,
    firing: 0,
});
static WAKE: Condvar = Condvar::new();
static DRIVER: OnceLock<()> = OnceLock::new();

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

/// `clearTimeout()` of a [`timer`]: it never fires.
pub fn cancel(id: u64) {
    lock().timers.retain(|timer| timer.seq != id);
    WAKE.notify_all();
}

fn schedule(delay: Duration, promise: Arc<Promise>) -> u64 {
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
        promise,
        log: log::current(),
    });
    WAKE.notify_all();
    seq
}

/// Whether a timer is waiting to fire: what can still settle a pending promise.
pub fn pending() -> bool {
    let queue = lock();
    !queue.timers.is_empty() || queue.firing > 0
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
fn drive() {
    loop {
        let timer = {
            let mut queue = lock();
            loop {
                let now = Instant::now();
                match next(&queue) {
                    None => queue = WAKE.wait(queue).unwrap_or_else(PoisonError::into_inner),
                    Some(index) if queue.timers[index].due <= now => {
                        queue.firing += 1;
                        break queue.timers.remove(index);
                    }
                    Some(index) => {
                        let wait = queue.timers[index].due - now;
                        queue = WAKE
                            .wait_timeout(queue, wait)
                            .unwrap_or_else(PoisonError::into_inner)
                            .0;
                    }
                }
            }
        };
        let _realm = crate::realm::enter();
        let _scope = log::scope(timer.log);
        timer.promise.settle(Ok(Value::Undefined));
        run_microtasks();
        lock().firing -= 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::js::{json, push};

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
