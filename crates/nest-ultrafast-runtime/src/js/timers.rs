//! Node's timers, as far as translated code can use them: the promise of
//! `new Promise((resolve) => setTimeout(resolve, ms))`, the timer globals of the
//! application's own code (`setTimeout(() => ..., ms)`, `setInterval(...)`,
//! `clearTimeout()`/`clearInterval()` and the `Timeout` objects they return, M17b:
//! [`set`], [`clear`], [`method`]), and the callback timers of package support
//! (@nestjs/schedule's jobs, [`callback`]).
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
//!   `0`, negative, too large) becomes 1, with Node 26's warnings ([`timeout_after`]);
//! - the timer waits that delay truncated to whole milliseconds (`insert()`:
//!   `MathTrunc(msecs)`, also when `refresh()` or an interval re-arms it), so `1.9` and
//!   `'1.5'` are 1 ms timers that fire in creation order with the other 1 ms timers;
//! - a timer starts at the loop's clock in whole milliseconds (`getLibuvNow()`, libuv's
//!   `uv_now` after `uv_update_time`: [`loop_now`]) and fires once its delay has passed
//!   since; Node keeps one list per delay, in the order timers were added to it, and a
//!   list's first timer fires before the others of the list ([`next`]); due timers fire
//!   in the order they expire, and timers with the same expiry in the order they were
//!   created;
//! - each callback is followed by the microtask queue (`processTicksAndRejections`);
//! - an interval is due again `repeat` after the loop's clock read before its callback
//!   ran, and is added to its list after the callback returned (behind a timer of the
//!   same delay the callback made); its id stays the same, so clearing it in its own
//!   callback stops it;
//! - an `unref()`ed timer does not keep anything waiting ([`pending`]).
//!
//! A callback timer runs under no request: its callback belongs to none
//! ([`crate::log::scope`] `None`).
//!
//! A `Timeout` of the application ([`Timeout`]) keeps the state Node keeps on the object
//! (`_onTimeout`, `_idleTimeout`, `_repeat`, `[kRefed]`, `_destroyed`) and changes it at
//! the same steps as Node 26's `lib/timers.js` and `lib/internal/timers.js`: `clearTimeout`
//! (`unenroll`), `refresh()` (`insertGuarded`), `ref()`/`unref()`/`hasRef()`, and what
//! `listOnTimeout` does around the callback. What its callback throws, or a rejection of
//! the promise an `async` callback returns, is an uncaught exception: Node prints it and
//! ends the process with status 1 (a throw at once, before any microtask; a rejection
//! once the microtask queue is empty: [`uncaught`]). The source line and caret Node
//! prints above the error, and V8's stack frames, have no counterpart in a binary
//! (docs/diagnostics.md, Known differences).

use std::{
    io::Write,
    sync::{
        Arc, Mutex, MutexGuard, OnceLock, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use tokio::sync::Notify;

use super::{
    JsString, Object, TypeError, Value,
    function::Function,
    node::NodeObject,
    promise::{Promise, run_microtasks},
};
use crate::exception::Thrown;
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
    /// Calls the callback of a `Timeout` of the application.
    Timeout(Arc<Timeout>),
}

/// A `Timeout` that `setTimeout()`/`setInterval()` of the application returned: Node's
/// object, by its state.
pub struct Timeout {
    /// What the queue names it by (an interval keeps it).
    id: u64,
    state: Mutex<TimeoutState>,
}

/// The fields of Node's `Timeout` that its methods and `clearTimeout()` read and write.
struct TimeoutState {
    /// `_onTimeout`: `None` once `clearTimeout()` cleared it.
    on_timeout: Option<Function>,
    /// `_idleTimeout`, in milliseconds: -1 once `clearTimeout()` unenrolled it, which
    /// `refresh()` then leaves alone.
    idle: f64,
    /// `_repeat`: an interval's delay.
    repeat: Option<f64>,
    /// `[kRefed]`: `hasRef()`; a ref'd active timer keeps the process waiting.
    refed: bool,
    /// `_destroyed`: cleared, or fired and not active again.
    destroyed: bool,
}

impl std::fmt::Debug for Timeout {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Timeout")
    }
}

impl Timeout {
    fn state(&self) -> MutexGuard<'_, TimeoutState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

struct Timer {
    due: Instant,
    /// The delay in whole milliseconds: the list Node keeps the timer in.
    wait: Duration,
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
    /// The `Timeout` whose callback runs: it keeps the process waiting while it is
    /// ref'd and not cleared, as Node counts it until its callback returns.
    current: Option<Arc<Timeout>>,
}

static QUEUE: Mutex<Queue> = Mutex::new(Queue {
    timers: Vec::new(),
    seq: 0,
    firing: Vec::new(),
    cleared: Vec::new(),
    current: None,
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

/// The delay of Node's `new Timeout(callback, after)` (`setTimeout`, `setInterval`), with
/// the warnings Node 26 prints on stderr for a delay it sets to 1: every time for one
/// above 2^31 - 1, once per process for a negative one and for `NaN`. (Node 22 warns
/// only about the first.) `undefined` is 1 without a warning.
pub fn timeout_after(after: &Value) -> Result<f64, TypeError> {
    if let Value::Undefined = after {
        return Ok(1.0);
    }
    let after = after.to_number()?;
    if (1.0..=TIMEOUT_MAX).contains(&after) {
        return Ok(after);
    }
    let shown = super::number::to_string(after);
    if after > TIMEOUT_MAX {
        warn(
            "TimeoutOverflowWarning",
            &format!("{shown} does not fit into a 32-bit signed integer."),
        );
    } else if after < 0.0 && !WARNED_NEGATIVE.swap(true, Ordering::Relaxed) {
        warn(
            "TimeoutNegativeWarning",
            &format!("{shown} is a negative number."),
        );
    } else if after.is_nan() && !WARNED_NAN.swap(true, Ordering::Relaxed) {
        warn("TimeoutNaNWarning", &format!("{shown} is not a number."));
    }
    Ok(1.0)
}

/// How long a timer of delay `ms` waits: Node's `insert()` truncates the delay
/// (`MathTrunc(msecs)`, "so that accuracy of sub-millisecond timers is not assumed") after
/// the `Timeout` constructor coerced it, and keeps the timer in the list of that whole
/// number of milliseconds.
fn after_ms(ms: f64) -> Duration {
    // A delay is at least 1 once coerced; `as` saturates whatever else comes in.
    Duration::from_millis(ms.trunc() as u64)
}

static WARNED: AtomicBool = AtomicBool::new(false);
static WARNED_NEGATIVE: AtomicBool = AtomicBool::new(false);
static WARNED_NAN: AtomicBool = AtomicBool::new(false);

/// `process.emitWarning(message + '\nTimeout duration was set to 1.', name)` as Node
/// prints it: `(node:<pid>) <name>: <message>`, and after the process's first warning
/// the hint to `--trace-warnings`.
fn warn(name: &str, message: &str) {
    let mut text = format!(
        "(node:{}) {name}: {message}\nTimeout duration was set to 1.\n",
        std::process::id()
    );
    if !WARNED.swap(true, Ordering::Relaxed) {
        text.push_str("(Use `node --trace-warnings ...` to show where the warning was created)\n");
    }
    let _ = std::io::stderr().lock().write_all(text.as_bytes());
}

/// `new Promise((resolve) => setTimeout(resolve, after))`: a promise that is fulfilled
/// with `undefined` by a timer callback once `after` milliseconds have passed.
pub fn delay(after: &Value) -> Result<Value, TypeError> {
    let ms = timeout_after(after)?;
    let promise = Promise::pending();
    schedule(after_ms(ms), Arc::clone(&promise));
    Ok(Value::Promise(promise))
}

/// A timer of a package's runtime support (Prisma's transaction timeout, an `unref()`ed
/// `setTimeout`): its promise is fulfilled once `ms` milliseconds have passed, unless
/// [`cancel`] took it back first (`clearTimeout`). Returns the promise and the timer's id.
pub fn timer(ms: f64) -> (Arc<Promise>, u64) {
    let promise = Promise::pending();
    let seq = schedule(after_ms(ms), Arc::clone(&promise));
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
    let delay = after_ms(ms);
    push(
        delay,
        Fire::Callback(callback),
        repeat.then_some(delay),
        unref,
        None,
    )
}

/// `setTimeout(callback, after)` (`repeat: false`) or `setInterval(callback, after)` of
/// the application: `args` are the callback (a function value) and the delay. Returns
/// the `Timeout` object.
pub fn set(args: &[Value], repeat: bool) -> Result<Value, Thrown> {
    // `validateFunction(callback, 'callback')`
    let Some(callback) = args.first().and_then(Value::as_function) else {
        return Err(super::node::invalid_arg_type(
            "\"callback\" argument",
            "of type function",
            args.first().unwrap_or(&Value::Undefined),
        ));
    };
    let ms = timeout_after(args.get(1).unwrap_or(&Value::Undefined))?;
    let mut queue = lock();
    queue.seq += 1;
    let id = queue.seq;
    let timeout = Arc::new(Timeout {
        id,
        state: Mutex::new(TimeoutState {
            on_timeout: Some(callback),
            idle: ms,
            repeat: repeat.then_some(ms),
            refed: true,
            destroyed: false,
        }),
    });
    enqueue(&mut queue, &timeout, ms);
    drop(queue);
    Ok(Value::from_object(Object::node_object(
        NodeObject::Timeout(timeout),
    )))
}

/// Puts `timeout` in the queue to fire `ms` from now (Node's `insert()`), after taking
/// it out of where it was.
fn enqueue(queue: &mut Queue, timeout: &Arc<Timeout>, ms: f64) {
    start_driver();
    queue.timers.retain(|timer| timer.id != timeout.id);
    queue.seq += 1;
    let seq = queue.seq;
    let wait = after_ms(ms);
    queue.timers.push(Timer {
        due: loop_now() + wait,
        wait,
        seq,
        id: timeout.id,
        fire: Fire::Timeout(Arc::clone(timeout)),
        repeat: None,
        unref: false,
        log: None,
    });
    wake();
}

/// The `Timeout` `value` is, if it is one.
pub fn timeout_of(value: &Value) -> Option<Arc<Timeout>> {
    let Value::Object(object) = value else {
        return None;
    };
    match object.borrow().node() {
        Some(NodeObject::Timeout(timeout)) => Some(Arc::clone(timeout)),
        _ => None,
    }
}

/// `clearTimeout(timer)` / `clearInterval(timer)`: a `Timeout` with a callback loses it
/// and leaves the queue (`unenroll`); anything else does nothing, since no `Timeout`'s
/// primitive (its async id) is ever handed out here. An object of another kind with an
/// `_onTimeout` would be unenrolled by Node as if it were a timer: refused.
pub fn clear(timer: &Value) -> Result<Value, Thrown> {
    if let Some(timeout) = timeout_of(timer) {
        let mut queue = lock();
        let mut state = timeout.state();
        if state.on_timeout.is_some() {
            state.on_timeout = None;
            unenroll(&mut queue, &timeout, &mut state);
        }
        drop(state);
        drop(queue);
        wake();
        return Ok(Value::Undefined);
    }
    if let Value::Object(object) = timer
        && object
            .borrow()
            .get(&JsString::from("_onTimeout"))
            .is_some_and(|value| value.truthy())
    {
        return Err(Thrown::unsupported(
            "`clearTimeout()` of an object with an `_onTimeout` that is no `Timeout`".to_owned(),
        ));
    }
    Ok(Value::Undefined)
}

/// Node's `unenroll(item)`: out of the queue for good (`refresh()` does nothing after it).
fn unenroll(queue: &mut Queue, timeout: &Timeout, state: &mut TimeoutState) {
    if state.destroyed {
        return;
    }
    state.destroyed = true;
    queue.timers.retain(|timer| timer.id != timeout.id);
    state.idle = -1.0;
}

/// A method of `Timeout.prototype` called on `this`, the `Timeout` `timeout`: `hasRef`,
/// `ref`, `unref`, `refresh` and `close`. `None` for any other name.
pub fn method(name: &str, timeout: &Arc<Timeout>, this: &Value) -> Option<Result<Value, Thrown>> {
    match name {
        "hasRef" => Some(Ok(Value::Bool(timeout.state().refed))),
        "ref" | "unref" => {
            timeout.state().refed = name == "ref";
            wake();
            Some(Ok(this.clone()))
        }
        "refresh" => {
            // `insertGuarded(this, this[kRefed])`
            let mut queue = lock();
            let mut state = timeout.state();
            if state.idle >= 0.0 {
                let ms = state.idle;
                state.destroyed = false;
                drop(state);
                enqueue(&mut queue, timeout, ms);
            }
            Some(Ok(this.clone()))
        }
        "close" => Some(clear(this).map(|_| this.clone())),
        _ => None,
    }
}

/// An exception that reached the top of a timer callback of the application: what it
/// threw (`from_promise: false`), or the reason its promise was rejected for, once the
/// microtask queue is empty ([`super::promise::run_microtasks`]). Node prints it on stderr
/// (after a source line and a caret, with V8's frames: not reproduced) and ends the
/// process with status 1, whatever else is waiting. A refusal of nest-ultrafast is said
/// so on a line of its own, and the process goes on, as for a job of @nestjs/schedule.
pub fn uncaught(thrown: Thrown, from_promise: bool) {
    uncaught_in("a timer callback", thrown, from_promise);
}

/// The same for `what` else the runtime calls.
pub fn uncaught_in(what: &str, thrown: Thrown, from_promise: bool) {
    let text = match &thrown {
        Thrown::Exit(_) => return,
        Thrown::Unsupported(_) => {
            eprintln!("nest-ultrafast: {what} stopped: {}", thrown.report());
            return;
        }
        Thrown::String(text) if from_promise => format!(
            "UnhandledPromiseRejection: This error originated either by throwing inside of an async function without a catch block, or by rejecting a promise which was not handled with .catch(). The promise rejected with the reason \"{}\". {{\n  code: 'ERR_UNHANDLED_REJECTION'\n}}",
            text.to_string_lossy()
        ),
        Thrown::String(text) => format!(
            "{}\n(Use `node --trace-uncaught ...` to show where the exception was thrown)",
            text.to_string_lossy()
        ),
        _ if thrown.printed().is_some() => super::inspect::inspect(&Value::from_object(
            Object::caught(Arc::new(thrown.clone())),
        ))
        .to_string_lossy(),
        _ => format!(
            "nest-ultrafast: {what} threw {}: an uncaught exception, which ends the process with status 1",
            thrown.report()
        ),
    };
    let _ = std::io::stdout().lock().flush();
    let _ = std::io::stderr()
        .lock()
        .write_all(format!("{text}\n").as_bytes());
    let _ = crate::boot::exit(1);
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
    start_driver();
    let mut queue = lock();
    queue.seq += 1;
    let seq = queue.seq;
    queue.timers.push(Timer {
        due: loop_now() + delay,
        wait: delay,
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

fn start_driver() {
    DRIVER.get_or_init(|| {
        std::thread::Builder::new()
            .name("nest-ultrafast-timers".to_owned())
            .stack_size(crate::stack::SIZE)
            .spawn(|| {
                crate::stack::sized();
                drive();
            })
            .expect("the timer thread starts");
    });
}

/// Whether a queued timer keeps the process waiting: not `unref()`ed.
fn refed(timer: &Timer) -> bool {
    match &timer.fire {
        Fire::Timeout(timeout) => timeout.state().refed,
        _ => !timer.unref,
    }
}

/// Whether a timer that is not `unref()`ed is waiting to fire: what can still settle a
/// pending promise.
pub fn pending() -> bool {
    let queue = lock();
    queue.timers.iter().any(refed)
        || queue.firing.iter().any(|(_, r)| *r)
        || queue.current.as_ref().is_some_and(|timeout| {
            let state = timeout.state();
            state.refed && !state.destroyed
        })
}

/// The index of the timer that fires next: of the first timer of each delay's list (the
/// one added to it first), the one that expires first.
fn next(queue: &Queue) -> Option<usize> {
    let mut heads: Vec<usize> = Vec::new();
    for (index, timer) in queue.timers.iter().enumerate() {
        match heads
            .iter_mut()
            .find(|head| queue.timers[**head].wait == timer.wait)
        {
            Some(head) if timer.seq < queue.timers[*head].seq => *head = index,
            Some(_) => {}
            None => heads.push(index),
        }
    }
    heads
        .into_iter()
        .min_by_key(|index| (queue.timers[*index].due, queue.timers[*index].seq))
}

/// Node's `getLibuvNow()`: libuv's clock, brought up to date, in whole milliseconds. A
/// timer starts at it, and an interval is re-armed from it as read before its callback.
fn loop_now() -> Instant {
    static ORIGIN: OnceLock<Instant> = OnceLock::new();
    let origin = *ORIGIN.get_or_init(Instant::now);
    origin + Duration::from_millis(origin.elapsed().as_millis() as u64)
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
                    // The process ends: no more JavaScript runs.
                    _ if crate::boot::exiting().is_some() => None,
                    None => None,
                    Some(index) if queue.timers[index].due <= now => {
                        let timer = queue.timers.remove(index);
                        match &timer.fire {
                            Fire::Timeout(timeout) => queue.current = Some(Arc::clone(timeout)),
                            _ => queue.firing.push((timer.id, !timer.unref)),
                        }
                        // `start = getLibuvNow()` before the callback.
                        break (timer, loop_now());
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
        let (timer, start) = timer;
        {
            let _realm = crate::realm::enter();
            let _scope = log::scope(timer.log.clone());
            match &timer.fire {
                Fire::Promise(promise) => promise.settle(Ok(Value::Undefined)),
                Fire::Callback(callback) => callback(),
                Fire::Timeout(timeout) => fire(timeout),
            }
            run_microtasks();
        }
        if let Fire::Timeout(timeout) = &timer.fire {
            fired(timeout, start);
            continue;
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
                due: start + repeat,
                seq,
                ..timer
            });
        }
    }
}

/// `timer._onTimeout()` in `listOnTimeout`: the callback with no arguments. A throw is an
/// uncaught exception at once; the promise an `async` callback returns is watched for a
/// rejection nothing else can handle.
fn fire(timeout: &Timeout) {
    let callback = timeout.state().on_timeout.clone();
    let Some(callback) = callback else {
        // Cleared after it fired, then refreshed: Node skips it.
        return;
    };
    match callback.call(Vec::new()) {
        Ok(Value::Promise(promise)) => promise.then(|settled| {
            if let Err(thrown) = settled {
                super::promise::unhandled(thrown);
            }
        }),
        Ok(_) => {}
        Err(thrown) => uncaught(thrown, false),
    }
}

/// The `finally` of `listOnTimeout` after `timeout`'s callback: an interval that was not
/// cleared is due again `repeat` after `start` (the loop's clock before its callback),
/// at the end of its list; a timeout that its callback did not make active again
/// (`refresh()`) is done.
fn fired(timeout: &Arc<Timeout>, start: Instant) {
    let mut queue = lock();
    queue.current = None;
    let mut state = timeout.state();
    let queued = queue.timers.iter().any(|timer| timer.id == timeout.id);
    match state.repeat {
        Some(repeat) if state.idle != -1.0 => {
            state.idle = repeat;
            drop(state);
            queue.timers.retain(|timer| timer.id != timeout.id);
            queue.seq += 1;
            let seq = queue.seq;
            let wait = after_ms(repeat);
            queue.timers.push(Timer {
                due: start + wait,
                wait,
                seq,
                id: timeout.id,
                fire: Fire::Timeout(Arc::clone(timeout)),
                repeat: None,
                unref: false,
                log: None,
            });
        }
        _ if queued => {}
        _ if state.destroyed => state.on_timeout = None,
        _ => state.destroyed = true,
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
    fn timeouts_keep_node_s_state_through_ref_clear_and_refresh() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let wait_for = |done: &dyn Fn() -> bool| {
            let deadline = Instant::now() + Duration::from_secs(20);
            while !done() {
                assert!(Instant::now() < deadline, "timed out");
                std::thread::sleep(Duration::from_millis(5));
            }
        };
        let queued = |timeout: &Timeout| {
            let queue = lock();
            queue
                .timers
                .iter()
                .find(|timer| timer.id == timeout.id)
                .map(refed)
        };
        let call = |name: &str, value: &Value| {
            let timeout = timeout_of(value).unwrap();
            method(name, &timeout, value).unwrap().unwrap()
        };
        let noop = Value::function(Function::new(|_| Ok(Value::Undefined)));
        // A pending timer keeps the process waiting until `unref()`, again after `ref()`.
        let t = set(&[noop.clone(), Value::Number(60_000.0)], false).unwrap();
        let timeout = timeout_of(&t).unwrap();
        assert_eq!(queued(&timeout), Some(true));
        assert!(matches!(call("unref", &t), Value::Object(_)));
        assert_eq!(queued(&timeout), Some(false));
        assert!(matches!(call("hasRef", &t), Value::Bool(false)));
        call("ref", &t);
        assert_eq!(queued(&timeout), Some(true));
        // `clearTimeout()` takes it out for good: `refresh()` then does nothing, and
        // `hasRef()` still says what `ref()`/`unref()` last set.
        clear(&t).unwrap();
        assert_eq!(queued(&timeout), None);
        call("refresh", &t);
        assert_eq!(queued(&timeout), None);
        assert!(matches!(call("hasRef", &t), Value::Bool(true)));
        // Clearing something else does nothing.
        for other in [
            Value::Undefined,
            Value::Null,
            Value::Number(1.0),
            Value::str("1"),
        ] {
            clear(&other).unwrap();
        }
        // A fired timeout is done; `refresh()` makes it fire again.
        let count = Arc::new(AtomicUsize::new(0));
        let counted = Arc::clone(&count);
        let f = set(
            &[
                Value::function(Function::new(move |_| {
                    counted.fetch_add(1, Ordering::SeqCst);
                    Ok(Value::Undefined)
                })),
                Value::Number(5.0),
            ],
            false,
        )
        .unwrap();
        let fired = timeout_of(&f).unwrap();
        wait_for(&|| count.load(Ordering::SeqCst) == 1 && fired.state().destroyed);
        assert_eq!(queued(&fired), None);
        call("refresh", &f);
        assert_eq!(queued(&fired), Some(true));
        wait_for(&|| count.load(Ordering::SeqCst) == 2 && fired.state().destroyed);
        // `close()` is `clearTimeout(this)` and returns it.
        let c = set(&[noop, Value::Number(60_000.0)], true).unwrap();
        let closed = call("close", &c);
        assert!(closed.address() == c.address());
        assert_eq!(queued(&timeout_of(&c).unwrap()), None);
        assert!(timeout_of(&c).unwrap().state().on_timeout.is_none());
    }

    #[test]
    fn delays_of_the_timer_globals_are_coerced_as_node_26_does() {
        let ms = |v: Value| timeout_after(&v).unwrap();
        assert_eq!(ms(Value::Undefined), 1.0);
        assert_eq!(ms(Value::Number(2.5)), 2.5);
        assert_eq!(ms(Value::str("20")), 20.0);
        for one in [
            Value::Number(0.0),
            Value::Number(0.5),
            Value::Number(-5.0),
            Value::Number(f64::NAN),
            Value::str("x"),
            Value::Number(2_147_483_648.0),
        ] {
            assert_eq!(ms(one), 1.0);
        }
        // Negative and NaN delays are warned about once per process.
        assert!(WARNED_NEGATIVE.load(Ordering::Relaxed) && WARNED_NAN.load(Ordering::Relaxed));
        // The coerced delay keeps its fraction; the timer waits its whole milliseconds.
        for (delay, waits) in [
            (1.0, 1),
            (1.9, 1),
            (2.999, 2),
            (2_147_483_647.0, 2_147_483_647),
        ] {
            assert_eq!(after_ms(delay), Duration::from_millis(waits));
        }
        assert_eq!(after_ms(ms(Value::str("1.5"))), Duration::from_millis(1));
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
