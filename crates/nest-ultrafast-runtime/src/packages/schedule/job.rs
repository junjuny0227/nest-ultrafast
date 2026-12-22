//! cron 4.4.0's `CronJob` (`dist/job.js`, the same in 4.4.1 and 4.4.2), as
//! `ScheduleModule`'s orchestrator makes it (`CronJob.from({ ...options, onTick, start })`
//! with the decorator's options) and as the application makes it (M17b: `new CronJob()`,
//! `CronJob.from()`, [`construct`]), without `onComplete`, `context` or `errorHandler`
//! (the frontend refuses them, and so does [`construct`]).
//!
//! - **`start()`** arms one `setTimeout` for `sendAt() - now` milliseconds (at least 1; a
//!   delay over 2^31 - 1 is armed in chunks through `remaining`). A timer that fires
//!   early by the wall clock re-arms for the rest. On time, it records `lastExecution`,
//!   marks the job inactive, starts it again (the next fire instant from now) and then
//!   calls `fireOnTick()`. A negative delay (a missed deadline) prints cron's
//!   `console.warn` line and fires at once within `threshold` milliseconds, else skips.
//! - **`fireOnTick()`** calls the tick callback: the explorer's async wrapper of a
//!   decorated method, which logs what the method throws ([`super::invoke`]), or the
//!   application's `onTick` with one argument (`undefined`, cron's `onComplete`), whose
//!   throw or rejection cron prints itself: `console.error('[Cron] error in callback',
//!   error)` (without V8's frames here). With `waitForCompletion` it awaits the
//!   callback's promise and skips a tick that arrives while it runs; without, it does
//!   not wait. It never rejects.
//! - **`stop()`** clears the timer and marks the job inactive; with
//!   `waitForCompletion` it returns a promise that polls every 100 ms until the running
//!   callback has ended (what `beforeApplicationShutdown` awaits).
//!
//! Wall-clock reads are `Date.now()` ([`js::date::now`]); timers wait on the monotonic
//! clock, as Node's libuv timers do.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use super::{
    cron::{CronProblem, CronRelease, CronTime},
    datetime::DateTime,
};
use crate::{
    Outcome, Thrown,
    di::{self, Injected, Instance},
    js::{self, JsString, Object, Value, date, function::Function, inspect, timers},
};

/// `MAXDELAY` of `start()`: 2^31 - 1.
const MAX_DELAY: f64 = 2_147_483_647.0;

/// The tick callback: calls the scheduled method and returns its wrapper's promise.
pub type Tick = Arc<dyn Fn() -> Value + Send + Sync>;

/// What a tick calls.
enum Callback {
    /// The explorer's wrapper of a decorated method.
    Decorator(Tick),
    /// The application's `onTick`: an arrow function.
    RunTime(Function),
}

/// A `CronJob`.
pub struct CronJob {
    /// `name` of the options (cron's own `this.name`, in its warnings only).
    name: Option<String>,
    wait_for_completion: bool,
    /// `Math.abs(threshold)`, 250 without it.
    threshold: f64,
    unref_timeout: bool,
    callback: Callback,
    state: Mutex<State>,
}

struct State {
    /// `cronTime` (`setTime()` replaces it).
    time: CronTime,
    /// `_isActive`
    active: bool,
    /// `_isCallbackRunning`
    callback_running: bool,
    /// `_timeout`: the armed timer's id.
    timer: Option<u64>,
    /// `lastExecution` (a time value)
    last_execution: Option<f64>,
}

impl State {
    fn new(time: CronTime) -> State {
        State {
            time,
            active: false,
            callback_running: false,
            timer: None,
            last_execution: None,
        }
    }
}

/// What cron throws for a `CronTime` problem, or the refusal of what is not reproduced.
pub(super) fn problem(problem: CronProblem) -> Thrown {
    match problem {
        CronProblem::Refused(text) => Thrown::unsupported(text),
        other => Thrown::exact_error(format!("Error: {}", other.message())),
    }
}

/// What one `start()` call's `callbackWrapper` closes over.
#[derive(Clone, Copy)]
struct Arm {
    start_time: f64,
    timeout: f64,
    remaining: f64,
}

impl CronJob {
    pub fn new(
        time: CronTime,
        name: Option<String>,
        wait_for_completion: bool,
        threshold: Option<f64>,
        unref_timeout: bool,
        tick: Tick,
    ) -> Arc<CronJob> {
        Arc::new(CronJob {
            name,
            wait_for_completion,
            threshold: threshold.map_or(250.0, f64::abs),
            unref_timeout,
            callback: Callback::Decorator(tick),
            state: Mutex::new(State::new(time)),
        })
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn time(&self) -> CronTime {
        self.state().time.clone()
    }

    /// `cronTime.getTimeout()`: `sendAt().toMillis() - DateTime.local().toMillis()`.
    fn get_timeout(&self) -> Result<f64, Thrown> {
        let now = date::now();
        let next = self.time().send_at(now).map_err(problem)?;
        Ok(next.to_millis() - now)
    }

    /// `start()` where nothing can take what it throws (the orchestrator's mount, the
    /// timer that re-arms the job): the binary says so on a line of its own.
    pub fn start_or_refuse(self: &Arc<Self>) {
        if self.start().is_err() {
            refuse_next_date(self.time().source());
        }
    }

    /// `start()`: what `getTimeout()` throws (no date within 8 years) leaves the job
    /// active, as in cron.
    pub fn start(self: &Arc<Self>) -> Result<(), Thrown> {
        {
            let mut state = self.state();
            if state.active {
                return Ok(());
            }
            state.active = true;
        }
        let timeout = self.get_timeout()?;
        let arm = Arc::new(Mutex::new(Arm {
            start_time: 0.0,
            timeout,
            remaining: 0.0,
        }));
        if timeout >= 0.0 {
            {
                let mut a = arm.lock().unwrap_or_else(PoisonError::into_inner);
                if a.timeout > MAX_DELAY {
                    a.remaining = a.timeout - MAX_DELAY;
                    a.timeout = MAX_DELAY;
                }
            }
            self.set_cron_timeout(&arm);
        } else {
            let missed = timeout.abs();
            let message = format!(
                "[Cron] Missed execution deadline by {}ms for job{} with cron expression '{}'",
                js::number::to_string(missed),
                self.name
                    .as_deref()
                    .filter(|name| !name.is_empty())
                    .map(|name| format!(" \"{name}\""))
                    .unwrap_or_default(),
                self.time().source()
            );
            if missed <= self.threshold {
                eprintln!("{message}. Executing immediately.");
                self.state().last_execution = Some(date::now());
                self.fire_on_tick();
            } else {
                eprintln!(
                    "{message}. Skipping execution as it exceeds threshold ({}ms).",
                    js::number::to_string(self.threshold)
                );
            }
            let timeout = self.get_timeout()?;
            arm.lock().unwrap_or_else(PoisonError::into_inner).timeout = timeout;
            self.set_cron_timeout(&arm);
        }
        Ok(())
    }

    /// `setCronTimeout(timeout)`
    fn set_cron_timeout(self: &Arc<Self>, arm: &Arc<Mutex<Arm>>) {
        let delay = {
            let mut a = arm.lock().unwrap_or_else(PoisonError::into_inner);
            a.start_time = date::now();
            a.timeout.max(1.0)
        };
        let job = Arc::clone(self);
        let shared = Arc::clone(arm);
        let id = timers::callback(
            delay,
            false,
            self.unref_timeout,
            Arc::new(move || job.callback_wrapper(&shared)),
        );
        self.state().timer = Some(id);
    }

    /// `callbackWrapper` of `start()`.
    fn callback_wrapper(self: &Arc<Self>, arm: &Arc<Mutex<Arm>>) {
        let rearm = {
            let mut a = arm.lock().unwrap_or_else(PoisonError::into_inner);
            let diff = a.start_time + a.timeout - date::now();
            if diff > 0.0 {
                let mut next = self.get_timeout().unwrap_or(f64::NAN);
                if next > diff {
                    next = diff;
                }
                a.remaining += next;
            }
            // `if (remaining)`
            if a.remaining != 0.0 && !a.remaining.is_nan() {
                if a.remaining > MAX_DELAY {
                    a.remaining -= MAX_DELAY;
                    a.timeout = MAX_DELAY;
                } else {
                    a.timeout = a.remaining;
                    a.remaining = 0.0;
                }
                true
            } else {
                false
            }
        };
        if rearm {
            self.set_cron_timeout(arm);
            return;
        }
        {
            let mut state = self.state();
            state.last_execution = Some(date::now());
            state.active = false;
        }
        self.start_or_refuse();
        self.fire_on_tick();
    }

    /// `fireOnTick()`, the promise it returns.
    pub fn fire_on_tick(self: &Arc<Self>) -> Value {
        {
            let mut state = self.state();
            if self.wait_for_completion && state.callback_running {
                return js::promise_resolve(Value::Undefined);
            }
            state.callback_running = true;
        }
        let tick = match &self.callback {
            Callback::Decorator(tick) => tick,
            Callback::RunTime(function) => return self.fire_run_time(function),
        };
        let result = tick();
        if !self.wait_for_completion {
            self.state().callback_running = false;
            return js::promise_resolve(Value::Undefined);
        }
        let job = Arc::clone(self);
        js::async_fn(async move {
            // The explorer's wrapper never rejects: it logs what the method throws.
            let _ = js::await_value(result).await;
            job.state().callback_running = false;
            Ok(Value::Undefined)
        })
    }

    /// `fireOnTick()` of a job the application made: `onTick` called with `undefined`; a
    /// sync throw, or the rejection of the promise it returns, is printed by cron.
    fn fire_run_time(self: &Arc<Self>, function: &Function) -> Value {
        let result = function.call(vec![Value::Undefined]);
        let promise = match result {
            Err(thrown) => {
                self.report(thrown);
                None
            }
            Ok(value @ Value::Promise(_)) => Some(value),
            Ok(_) => None,
        };
        match promise {
            Some(promise) if self.wait_for_completion => {
                let job = Arc::clone(self);
                js::async_fn(async move {
                    if let Err(thrown) = js::await_value(promise).await {
                        job.report(thrown);
                    }
                    job.state().callback_running = false;
                    Ok(Value::Undefined)
                })
            }
            promise => {
                self.state().callback_running = false;
                if let Some(promise) = promise {
                    // `result.catch(error => console.error(...))`
                    let job = Arc::clone(self);
                    let _ = js::async_fn(async move {
                        if let Err(thrown) = js::await_value(promise).await {
                            job.report(thrown);
                        }
                        Ok(Value::Undefined)
                    });
                }
                js::promise_resolve(Value::Undefined)
            }
        }
    }

    /// `console.error('[Cron] error in callback', error)`: the error as `util.inspect`
    /// prints it, without V8's frames; where its text is not reproduced, or for a
    /// refusal, the binary's own line.
    fn report(&self, thrown: Thrown) {
        let source = self.time().source().to_owned();
        match &thrown {
            Thrown::Exit(_) => {}
            Thrown::Unsupported(_) => eprintln!(
                "nest-ultrafast: the cron job '{source}' stopped: {}",
                thrown.report()
            ),
            _ => {
                let value = match &thrown {
                    Thrown::String(text) => Value::String(text.clone()),
                    _ => Value::from_object(Object::caught(Arc::new(thrown.clone()))),
                };
                if inspect::console_error(&[Value::str("[Cron] error in callback"), value]).is_err()
                {
                    eprintln!(
                        "nest-ultrafast: the cron job '{source}' threw an error whose text nest-ultrafast does not reproduce, so cron's `[Cron] error in callback` line of it is not written (the runtime's own wording: `{}`)",
                        thrown.report()
                    );
                }
            }
        }
    }

    /// `setTime(time)`
    fn set_time(self: &Arc<Self>, time: &Value) -> Outcome {
        let Some(time) = TimeValue::of(time) else {
            return Err(Thrown::exact_error(
                "Error: time must be an instance of CronTime.",
            ));
        };
        let was_running = self.state().active;
        let _ = self.stop();
        self.state().time = time;
        if was_running {
            self.start()?;
        }
        Ok(Value::Undefined)
    }

    /// `stop()`: `undefined`, or with `waitForCompletion` the promise that settles once the
    /// running callback has ended.
    pub fn stop(self: &Arc<Self>) -> Value {
        let timer = {
            let mut state = self.state();
            state.active = false;
            state.timer.take()
        };
        if let Some(id) = timer {
            timers::cancel(id);
        }
        if !self.wait_for_completion {
            return Value::Undefined;
        }
        let job = Arc::clone(self);
        js::async_fn(async move {
            // `Promise.resolve().then(async () => ...)`
            js::await_value(Value::Undefined).await?;
            // `_waitForJobCompletion()`
            while job.state().callback_running {
                js::await_value(timers::delay(&Value::Number(100.0))?).await?;
            }
            Ok(Value::Undefined)
        })
    }

    /// `lastDate()`: the `Date` of the last tick, or `null`.
    pub fn last_date(&self) -> Value {
        match self.state().last_execution {
            Some(time) => Value::from_object(Object::date(time)),
            None => Value::Null,
        }
    }

    /// The job as the value the registry's `Map` holds and `getCronJob()` returns.
    pub fn value(self: &Arc<Self>) -> Value {
        let instance: Instance = Arc::clone(self) as Instance;
        Value::from_object(Object::injected(Injected::Object {
            instance,
            dispatch: Some(Arc::new(CronJob::dispatch)),
        }))
    }

    /// The job a value of the registry's `Map` is, if it is one.
    pub fn of(value: &Value) -> Option<Arc<CronJob>> {
        let Value::Object(object) = value else {
            return None;
        };
        match object.borrow().injected_instance()? {
            Injected::Object { instance, .. } => Arc::clone(instance).downcast::<CronJob>().ok(),
            Injected::Value(_) => None,
        }
    }

    /// The methods translated code may call on a job, and the getters `isActive` and
    /// `isCallbackRunning` (read by their name).
    pub fn dispatch(instance: &Instance, method: &str, args: Vec<Value>) -> Option<Outcome> {
        let job = di::cast::<CronJob>(instance);
        Some(match method {
            "start" => job.start().map(|()| Value::Undefined),
            "stop" => Ok(job.stop()),
            "lastDate" => Ok(job.last_date()),
            "fireOnTick" => Ok(job.fire_on_tick()),
            "nextDate" => send_at(&job.time(), &Value::Undefined),
            // `this.cronTime.sendAt(i ?? 0)`
            "nextDates" => {
                let i = di::arg(&args, 0);
                let i = if i.is_nullish() {
                    Value::Number(0.0)
                } else {
                    i
                };
                send_at(&job.time(), &i)
            }
            "setTime" => job.set_time(&di::arg(&args, 0)),
            "isActive" => Ok(Value::Bool(job.state().active)),
            "isCallbackRunning" => Ok(Value::Bool(job.state().callback_running)),
            _ => return None,
        })
    }
}

/// `cronTime.sendAt(i)`: one `DateTime` for `undefined`, NaN or a negative `i`, else an
/// array of `i` of them.
fn send_at(time: &CronTime, i: &Value) -> Outcome {
    let now = date::now();
    let n = match i {
        Value::Undefined => f64::NAN,
        other => other.to_number()?,
    };
    if n.is_nan() || n < 0.0 {
        return Ok(time.send_at(now).map_err(problem)?.value());
    }
    let dates = time.send_at_n(n, now).map_err(problem)?;
    Ok(Value::array(
        dates.into_iter().map(DateTime::value).collect(),
    ))
}

fn arg(args: &[Value], index: usize) -> Value {
    di::arg(args, index)
}

/// `null`/`undefined` as `None`, a string as `Some`, anything else refused.
fn string_arg(value: &Value, what: &str) -> Result<Option<String>, Thrown> {
    match value {
        Value::Undefined | Value::Null => Ok(None),
        Value::String(text) => Ok(Some(text.to_string_lossy())),
        _ => Err(Thrown::unsupported(format!(
            "a {what} of a cron job that is not a string"
        ))),
    }
}

/// The `CronTime` of `(source, timeZone, utcOffset)`, as `new CronTime()` makes it.
fn cron_time(
    source: &Value,
    time_zone: &Value,
    utc_offset: &Value,
    release: CronRelease,
) -> Result<CronTime, Thrown> {
    // `if (timeZone != null && utcOffset != null)`
    if !time_zone.is_nullish() && !utc_offset.is_nullish() {
        return Err(problem(CronProblem::Exclusive));
    }
    let zone = string_arg(time_zone, "`timeZone`")?;
    let offset = match utc_offset {
        Value::Undefined | Value::Null => None,
        Value::Number(minutes) => Some(*minutes),
        _ => {
            return Err(Thrown::unsupported(
                "a `utcOffset` of a cron job that is not a number".to_owned(),
            ));
        }
    };
    let Value::String(source) = source else {
        return Err(Thrown::unsupported(
            "a cron time that is not a string (a `Date` or luxon `DateTime`: a job that runs once)"
                .to_owned(),
        ));
    };
    CronTime::new(&source.to_string_lossy(), zone.as_deref(), offset, release).map_err(problem)
}

/// `new CronJob(cronTime, onTick, onComplete, start, timeZone, context, runOnInit,
/// utcOffset, unrefTimeout, waitForCompletion, errorHandler, name, threshold)` of the
/// application (the package call `cron.job`), as the job of the cron release `release`.
pub fn construct(release: CronRelease, args: &[Value]) -> Outcome {
    for (index, what) in [
        (2, "`onComplete`"),
        (5, "`context`"),
        (10, "`errorHandler`"),
    ] {
        if !arg(args, index).is_nullish() {
            return Err(Thrown::unsupported(format!(
                "{what} of a cron job other than `null` or `undefined`"
            )));
        }
    }
    let time = cron_time(&arg(args, 0), &arg(args, 4), &arg(args, 7), release)?;
    let Some(function) = arg(args, 1).as_function() else {
        return Err(Thrown::unsupported(
            "an `onTick` of a cron job that is no function (a command cron would spawn)".to_owned(),
        ));
    };
    let unref = arg(args, 8);
    let threshold = arg(args, 12);
    let name = arg(args, 11);
    let job = Arc::new(CronJob {
        // `this.name ? ` "${this.name}"` : ''` in the warning.
        name: if name.truthy() {
            Some(name.to_js_string()?.to_string_lossy())
        } else {
            None
        },
        wait_for_completion: arg(args, 9).truthy(),
        threshold: if threshold.is_nullish() {
            250.0
        } else {
            threshold.to_number()?.abs()
        },
        unref_timeout: !unref.is_nullish() && unref.truthy(),
        callback: Callback::RunTime(function),
        state: Mutex::new(State::new(time)),
    });
    let value = job.value();
    if arg(args, 6).truthy() {
        job.state().last_execution = Some(date::now());
        let _ = job.fire_on_tick();
    }
    if arg(args, 3).truthy() {
        job.start()?;
    }
    Ok(value)
}

/// `CronJob.from(params)` (the package call `cron.from`): the same job from an options
/// object.
pub fn from(release: CronRelease, params: &Value) -> Outcome {
    let Value::Object(object) = params else {
        return Err(Thrown::unsupported(
            "`CronJob.from()` of a value that is no object".to_owned(),
        ));
    };
    let read = |key: &str| {
        object
            .borrow()
            .get(&JsString::from(key))
            .cloned()
            .unwrap_or(Value::Undefined)
    };
    let names = [
        "cronTime",
        "onTick",
        "onComplete",
        "start",
        "timeZone",
        "context",
        "runOnInit",
        "utcOffset",
        "unrefTimeout",
        "waitForCompletion",
        "errorHandler",
        "name",
        "threshold",
    ];
    if !read("timeZone").is_nullish() && !read("utcOffset").is_nullish() {
        return Err(problem(CronProblem::Exclusive));
    }
    let args: Vec<Value> = names.iter().map(|key| read(key)).collect();
    construct(release, &args)
}

/// A `CronTime` the application holds (`new CronTime()`, the package call `cron.time`).
pub struct TimeValue(CronTime);

impl TimeValue {
    /// `new CronTime(source, timeZone, utcOffset)`.
    pub fn construct(release: CronRelease, args: &[Value]) -> Outcome {
        let time = cron_time(&arg(args, 0), &arg(args, 1), &arg(args, 2), release)?;
        let instance: Instance = Arc::new(TimeValue(time));
        Ok(Value::from_object(Object::injected(Injected::Object {
            instance,
            dispatch: Some(Arc::new(TimeValue::dispatch)),
        })))
    }

    /// The `CronTime` `value` is, if it is one.
    fn of(value: &Value) -> Option<CronTime> {
        let Value::Object(object) = value else {
            return None;
        };
        match object.borrow().injected_instance()? {
            Injected::Object { instance, .. } => Arc::clone(instance)
                .downcast::<TimeValue>()
                .ok()
                .map(|time| time.0.clone()),
            Injected::Value(_) => None,
        }
    }

    /// `sendAt(i)`, `getTimeout()` and `getNextDateFrom(start, timeZone)`.
    fn dispatch(instance: &Instance, method: &str, args: Vec<Value>) -> Option<Outcome> {
        let time = &di::cast::<TimeValue>(instance).0;
        Some(match method {
            "sendAt" => send_at(time, &arg(&args, 0)),
            "getTimeout" => {
                let now = date::now();
                time.send_at(now)
                    .map(|next| Value::Number(next.to_millis() - now))
                    .map_err(problem)
            }
            "getNextDateFrom" => next_date_from(time, &arg(&args, 0), &arg(&args, 1)),
            _ => return None,
        })
    }
}

/// `getNextDateFrom(start, timeZone)`: `start` a `Date` (in the process zone, as luxon
/// reads it) or a `DateTime`; a `timeZone` that is truthy moves it there.
fn next_date_from(time: &CronTime, start: &Value, time_zone: &Value) -> Outcome {
    let start = if let Some(ms) = start.date_value() {
        DateTime::from_js_date(ms).map_err(Thrown::unsupported)?
    } else if let Some(dt) = DateTime::of(start) {
        dt
    } else {
        return Err(Thrown::unsupported(
            "`getNextDateFrom()` of a start that is no `Date` or luxon `DateTime`".to_owned(),
        ));
    };
    let zone = if time_zone.truthy() {
        string_arg(time_zone, "time zone")?
    } else {
        None
    };
    time.get_next_date_from(&start, zone.as_deref(), date::now())
        .map(DateTime::value)
        .map_err(problem)
}

/// cron throws an error whose text has the current date when it finds no fire instant
/// within 8 years (the build refuses the expressions it can see that never fire): the
/// job stops, and the binary says so.
fn refuse_next_date(source: &str) {
    eprintln!(
        "nest-ultrafast: the cron job '{source}' has no next execution date that nest-ultrafast reproduces (cron throws `CronError: Something went wrong. No execution date was found in the next 8 years...` here), so it is not scheduled again"
    );
}
