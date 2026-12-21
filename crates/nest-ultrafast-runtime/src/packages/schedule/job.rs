//! cron 4.4.0's `CronJob` (`dist/job.js`), as `ScheduleModule`'s orchestrator makes it:
//! `CronJob.from({ ...options, onTick, start })` with the decorator's options and no
//! `onComplete`, `context`, `runOnInit` or `errorHandler`.
//!
//! - **`start()`** arms one `setTimeout` for `sendAt() - now` milliseconds (at least 1; a
//!   delay over 2^31 - 1 is armed in chunks through `remaining`). A timer that fires
//!   early by the wall clock re-arms for the rest. On time, it records `lastExecution`,
//!   marks the job inactive, starts it again (the next fire instant from now) and then
//!   calls `fireOnTick()`. A negative delay (a missed deadline) prints cron's
//!   `console.warn` line and fires at once within `threshold` milliseconds, else skips.
//! - **`fireOnTick()`** calls the tick callback (the explorer's async wrapper, which
//!   logs what the method throws: [`super::invoke`]). With `waitForCompletion` it awaits
//!   the callback's promise and skips a tick that arrives while it runs; without, it
//!   does not wait.
//! - **`stop()`** clears the timer and marks the job inactive; with
//!   `waitForCompletion` it returns a promise that polls every 100 ms until the running
//!   callback has ended (what `beforeApplicationShutdown` awaits).
//!
//! Wall-clock reads are `Date.now()` ([`js::date::now`]); timers wait on the monotonic
//! clock, as Node's libuv timers do.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use super::cron::CronTime;
use crate::{
    Outcome, Thrown,
    di::{self, Injected, Instance},
    js::{self, Object, Value, date, timers},
};

/// `MAXDELAY` of `start()`: 2^31 - 1.
const MAX_DELAY: f64 = 2_147_483_647.0;

/// The tick callback: calls the scheduled method and returns its wrapper's promise.
pub type Tick = Arc<dyn Fn() -> Value + Send + Sync>;

/// A `CronJob`.
pub struct CronJob {
    time: CronTime,
    /// `name` of the options (cron's own `this.name`, in its warnings only).
    name: Option<String>,
    wait_for_completion: bool,
    /// `Math.abs(threshold)`, 250 without it.
    threshold: f64,
    unref_timeout: bool,
    tick: Tick,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    /// `_isActive`
    active: bool,
    /// `_isCallbackRunning`
    callback_running: bool,
    /// `_timeout`: the armed timer's id.
    timer: Option<u64>,
    /// `lastExecution` (a time value)
    last_execution: Option<f64>,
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
            time,
            name,
            wait_for_completion,
            threshold: threshold.map_or(250.0, f64::abs),
            unref_timeout,
            tick,
            state: Mutex::new(State::default()),
        })
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// `cronTime.getTimeout()`: `sendAt() - now`, NaN where cron throws.
    fn get_timeout(&self) -> f64 {
        let now = date::now();
        self.time.next_after(now) - now
    }

    /// `start()`
    pub fn start(self: &Arc<Self>) {
        {
            let mut state = self.state();
            if state.active {
                return;
            }
            state.active = true;
        }
        let timeout = self.get_timeout();
        if timeout.is_nan() {
            refuse_next_date(self.time.source());
            return;
        }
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
                self.time.source()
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
            let timeout = self.get_timeout();
            if timeout.is_nan() {
                refuse_next_date(self.time.source());
                return;
            }
            arm.lock().unwrap_or_else(PoisonError::into_inner).timeout = timeout;
            self.set_cron_timeout(&arm);
        }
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
                let mut next = self.get_timeout();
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
        self.start();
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
        let result = (self.tick)();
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

    /// The methods translated code may call on a job it got from the registry.
    pub fn dispatch(instance: &Instance, method: &str, _args: Vec<Value>) -> Option<Outcome> {
        let job = di::cast::<CronJob>(instance);
        match method {
            "start" => {
                job.start();
                Some(Ok(Value::Undefined))
            }
            "stop" => Some(Ok(job.stop())),
            "lastDate" => Some(Ok(job.last_date())),
            "fireOnTick" => Some(Ok(job.fire_on_tick())),
            "nextDate" | "nextDates" => Some(Err(Thrown::unsupported(format!(
                "`{method}()` of a cron job (a luxon `DateTime`)"
            )))),
            _ => None,
        }
    }
}

/// cron throws an error whose text has the current date when it finds no fire instant
/// within 8 years (the build refuses the expressions it can see that never fire): the
/// job stops, and the binary says so.
fn refuse_next_date(source: &str) {
    eprintln!(
        "nest-ultrafast: the cron job '{source}' has no next execution date that nest-ultrafast reproduces (cron throws `CronError: Something went wrong. No execution date was found in the next 8 years...` here), so it is not scheduled again"
    );
}
