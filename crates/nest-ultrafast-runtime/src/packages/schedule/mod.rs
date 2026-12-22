//! `@nestjs/schedule` 12.x on cron 4.4.0 and luxon 3.7 (M17): `ScheduleModule.forRoot()`
//! with the application's `@Cron()`, `@Interval()` and `@Timeout()` methods, and the
//! `SchedulerRegistry` calls on the jobs they declare. The whole module sits behind the
//! runtime's cargo feature `schedule` (the tz data is about 0.2 MB), which the prebuilt
//! engine always has and native builds turn on only for an application that uses the
//! package (`codegen.rs runtime_features`).
//!
//! - [`cron`]: cron's `CronTime` (the parser and the next fire instant) and [`zone`]: the
//!   part of luxon's zone arithmetic cron uses, over the IANA time zone database
//!   jiff-tzdb bundles (the oracle Node's tz release).
//! - [`CronJob`]: cron's `CronJob` (start, the timer that re-arms itself, `fireOnTick`,
//!   `stop` with `waitForCompletion`).
//! - [`Registry`]: `SchedulerRegistry`, the jobs by name (`cronJobs` is a `Map` the
//!   application may hold: `getCronJobs()` returns it).
//! - [`Orchestrator`]: `ScheduleExplorer` and `SchedulerOrchestrator` in one class.
//!   `onModuleInit` (the explorer) walks `DiscoveryService`'s controllers, then its
//!   providers (aliases left out, as 12.0.4 does; the build refuses an alias of a class
//!   with jobs before 12.0.4), each instance's scheduled methods in declaration order
//!   ([`Mount`]), and registers them by name: the decorator's `name`, else a random
//!   UUID (a cron job's empty name too; an interval's or timeout's empty name stays
//!   `''`). A second job of one kind under one name throws Nest's `Error: <Kind> with the
//!   given name (<name>) already exists. Ignored.`, which fails the start.
//!   `onApplicationBootstrap` mounts the timeouts, then the intervals, then the cron
//!   jobs, each kind in registration order; `beforeApplicationShutdown` clears the
//!   timeouts and intervals and stops every cron job, waiting for those with
//!   `waitForCompletion` whose callback runs (12.0.3 and later; the build refuses the
//!   option before).
//!
//! **Invocation**: each tick calls Nest's wrapper, an async function `try { await
//! instance[method](...args) } catch (e) { logger.error(e) }` with `new
//! Logger('Scheduler')` ([`invoke`]). A cron job's method gets one argument
//! (`undefined`, cron's `onComplete`), the others none. The error is printed as
//! `util.inspect` prints it, without V8's frames (`Thrown::printed`); where its text is
//! not reproduced (a `TypeError` V8 raises), the binary writes a line of its own instead
//! (docs/diagnostics.md#known-differences). A job runs under no request; a throw stops
//! neither the job nor the others.

pub mod cron;
pub mod datetime;
mod job;
pub mod zone;

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

pub use job::CronJob;

use crate::{
    Outcome, Thrown,
    di::{self, Injected, Instance},
    env,
    js::{self, JsString, Object, Value, collections, timers},
    log::{self, Level},
};

/// A string argument of `@Cron()` as the build read it.
#[derive(Clone, Copy, Debug)]
pub enum MountText {
    /// A constant.
    Constant(&'static str),
    /// `process.env.NAME ?? fallback` (`or: false`) or `process.env.NAME || fallback`
    /// (`or: true`), a module-level value Node computes where the class is defined (M17b).
    /// The application cannot assign `process.env` and the build refuses the form next to
    /// @nestjs/config, so reading the variable when the job is mounted gives that value.
    Env {
        name: &'static str,
        fallback: &'static str,
        or: bool,
    },
}

impl MountText {
    /// The text Nest's decorator got.
    pub fn value(self) -> String {
        match self {
            MountText::Constant(text) => text.to_owned(),
            MountText::Env { name, fallback, or } => match env::var(name) {
                Some(value) if !(or && value.is_empty()) => value,
                _ => fallback.to_owned(),
            },
        }
    }
}

/// A cron job's zone as the decorator gave it.
#[derive(Clone, Copy, Debug)]
pub enum MountZone {
    /// Neither `timeZone` nor `utcOffset`: the process's zone when the job is created.
    System,
    /// `timeZone`
    Named(MountText),
    /// `utcOffset`, in minutes.
    UtcOffset(f64),
}

/// One scheduled method, as the build read its decorator.
#[derive(Clone, Copy, Debug)]
pub struct Mount {
    /// The class (graph index) whose method it is.
    pub class: usize,
    pub method: &'static str,
    pub kind: MountKind,
}

#[derive(Clone, Copy, Debug)]
pub enum MountKind {
    /// `@Cron(source, options)`
    Cron {
        source: MountText,
        zone: MountZone,
        name: Option<&'static str>,
        wait_for_completion: bool,
        threshold: Option<f64>,
        disabled: bool,
        initial_delay: Option<f64>,
        unref_timeout: bool,
        /// The cron release of the copy @nestjs/schedule loads.
        release: cron::CronRelease,
    },
    /// `@Interval([name,] ms)`
    Interval { name: Option<&'static str>, ms: f64 },
    /// `@Timeout([name,] ms)`
    Timeout { name: Option<&'static str>, ms: f64 },
}

/// `ScheduleModule.forRoot()`'s options and the program's scheduled methods.
#[derive(Clone, Copy, Debug)]
pub struct Plan {
    pub cron_jobs: bool,
    pub intervals: bool,
    pub timeouts: bool,
    pub jobs: &'static [Mount],
}

/// `SchedulerRegistry`
pub struct Registry {
    /// `cronJobs`: a JavaScript `Map` of name to job ([`CronJob::value`]).
    cron_jobs: Value,
    state: Mutex<Timers>,
}

#[derive(Default)]
struct Timers {
    /// `intervals` and `timeouts`: name and timer, in insertion order.
    intervals: Vec<(JsString, Handle)>,
    timeouts: Vec<(JsString, Handle)>,
}

/// A timer of the registry.
#[derive(Clone)]
enum Handle {
    /// A decorator's timer, by its id.
    Id(u64),
    /// A `Timeout` the application added (`addInterval()`/`addTimeout()`).
    Timeout(Value),
}

/// `NO_SCHEDULER_FOUND(kind, name)` as the `Error` the registry throws.
fn not_found(kind: &str, name: &Value) -> Thrown {
    if !name.truthy() {
        return Thrown::exact_error(format!(
            "Error: No {kind} was found. Check your configuration."
        ));
    }
    match name.to_js_string() {
        Ok(text) => Thrown::exact_error(format!(
            "Error: No {kind} was found with the given name ({}). Check that you created one with a decorator or with the create API.",
            text.to_string_lossy()
        )),
        Err(error) => error.into(),
    }
}

/// `DUPLICATE_SCHEDULER(kind, name)`
fn duplicate(kind: &str, name: &JsString) -> Thrown {
    Thrown::exact_error(format!(
        "Error: {kind} with the given name ({}) already exists. Ignored.",
        name.to_string_lossy()
    ))
}

fn arg(args: &[Value], index: usize) -> Value {
    args.get(index).cloned().unwrap_or(Value::Undefined)
}

impl Registry {
    /// `new SchedulerRegistry()`
    pub fn construct(_: &[Injected]) -> Result<Instance, Thrown> {
        Ok(Arc::new(Registry {
            cron_jobs: collections::construct(false, &[])?,
            state: Mutex::new(Timers::default()),
        }))
    }

    fn timers(&self) -> MutexGuard<'_, Timers> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn map<T>(&self, f: impl FnOnce(&mut collections::Table) -> T) -> T {
        let Value::Object(object) = &self.cron_jobs else {
            unreachable!("the registry's cron jobs are a Map")
        };
        let mut object = object.borrow();
        f(object.collection_mut().expect("a Map"))
    }

    /// `this.cronJobs.get(name)`
    fn cron_job(&self, name: &Value) -> Option<Value> {
        self.map(|table| table.get(name).cloned())
    }

    /// The cron job registered under `name`, as the orchestrator's `initialDelay` timer
    /// asks for it.
    fn registered(&self, name: &JsString) -> Option<Arc<CronJob>> {
        self.cron_job(&Value::String(name.clone()))
            .and_then(|value| CronJob::of(&value))
    }

    /// `addCronJob(name, job)`: the job object itself goes in the `Map` (what
    /// `getCronJob()` returns is the same object). Nest also wraps the job's `fireOnTick`
    /// in a logger, which never logs: cron's `fireOnTick()` never rejects.
    fn add_cron_job(&self, name: JsString, job: Value) -> Result<(), Thrown> {
        if self.registered(&name).is_some() {
            return Err(duplicate("Cron Job", &name));
        }
        self.map(|table| table.set(Value::String(name), job));
        Ok(())
    }

    /// `addCronJob(name, job)` of translated code.
    fn add_job_value(&self, name: &Value, job: Value) -> Outcome {
        let Value::String(name) = name else {
            return Err(Thrown::unsupported(
                "`addCronJob()` with a name that is not a string".to_owned(),
            ));
        };
        if CronJob::of(&job).is_none() {
            return Err(Thrown::unsupported(
                "`addCronJob()` of a value that is no cron job".to_owned(),
            ));
        }
        self.add_cron_job(name.clone(), job)?;
        Ok(Value::Undefined)
    }

    /// `addInterval(name, ref)` / `addTimeout(name, ref)` of translated code: `ref` a
    /// `Timeout` of `setInterval()`/`setTimeout()`, kept as the object.
    fn add_timer_value(&self, interval: bool, name: &Value, timer: Value) -> Outcome {
        let method = if interval {
            "addInterval"
        } else {
            "addTimeout"
        };
        let Value::String(name) = name else {
            return Err(Thrown::unsupported(format!(
                "`{method}()` with a name that is not a string"
            )));
        };
        if timers::timeout_of(&timer).is_none() {
            return Err(Thrown::unsupported(format!(
                "`{method}()` of a value that is no `Timeout`"
            )));
        }
        self.add_timer(interval, name.clone(), Handle::Timeout(timer))?;
        Ok(Value::Undefined)
    }

    /// `addInterval(name, ref)` / `addTimeout(name, ref)`
    fn add_timer(&self, interval: bool, name: JsString, id: Handle) -> Result<(), Thrown> {
        let mut timers = self.timers();
        let list = if interval {
            &mut timers.intervals
        } else {
            &mut timers.timeouts
        };
        if list.iter().any(|(n, _)| *n == name) {
            return Err(duplicate(
                if interval { "Interval" } else { "Timeout" },
                &name,
            ));
        }
        list.push((name, id));
        Ok(())
    }

    /// `doesExist(type, name)`
    fn does_exist(&self, args: &[Value]) -> Value {
        let kind = arg(args, 0);
        let name = arg(args, 1);
        let is = |text: &str| kind.strict_equals(&Value::str(text));
        Value::Bool(if is("cron") {
            self.cron_job(&name).is_some()
        } else if is("interval") || is("timeout") {
            self.timer_index(is("interval"), &name).is_some()
        } else {
            false
        })
    }

    fn timer_index(&self, interval: bool, name: &Value) -> Option<usize> {
        let Value::String(name) = name else {
            return None;
        };
        let timers = self.timers();
        let list = if interval {
            &timers.intervals
        } else {
            &timers.timeouts
        };
        list.iter().position(|(n, _)| n == name)
    }

    /// `getCronJob(name)`
    fn get_cron_job(&self, name: &Value) -> Outcome {
        self.cron_job(name)
            .ok_or_else(|| not_found("Cron Job", name))
    }

    /// `deleteCronJob(name)`: `getCronJob(name).stop()`, then out of the map.
    fn delete_cron_job(&self, name: &Value) -> Outcome {
        let job = self.get_cron_job(name)?;
        if let Some(job) = CronJob::of(&job) {
            job.stop();
        }
        self.map(|table| table.delete(name));
        Ok(Value::Undefined)
    }

    /// `deleteInterval(name)` / `deleteTimeout(name)`: cleared, then out of the list.
    fn delete_timer(&self, interval: bool, name: &Value) -> Outcome {
        let Some(index) = self.timer_index(interval, name) else {
            return Err(not_found(
                if interval { "Interval" } else { "Timeout" },
                name,
            ));
        };
        let (_, handle) = {
            let mut timers = self.timers();
            if interval {
                timers.intervals.remove(index)
            } else {
                timers.timeouts.remove(index)
            }
        };
        match handle {
            Handle::Id(id) => timers::cancel(id),
            Handle::Timeout(timeout) => {
                timers::clear(&timeout)?;
            }
        }
        Ok(Value::Undefined)
    }

    /// `getIntervals()` / `getTimeouts()`: their names (fired timeouts stay listed).
    fn names(&self, interval: bool) -> Value {
        let timers = self.timers();
        let list = if interval {
            &timers.intervals
        } else {
            &timers.timeouts
        };
        Value::array(
            list.iter()
                .map(|(name, _)| Value::String(name.clone()))
                .collect(),
        )
    }

    /// The registry's methods by name, for `this.schedulerRegistry.x(...)` in translated
    /// code. The `Timeout` of a decorator's interval or timeout (`getInterval()`,
    /// `getTimeout()`) is refused: the binary keeps no such object for it.
    pub fn dispatch(instance: &Instance, method: &str, args: Vec<Value>) -> Option<Outcome> {
        let this = di::cast::<Registry>(instance);
        let name = arg(&args, 0);
        Some(match method {
            "doesExist" => Ok(this.does_exist(&args)),
            "getCronJob" => this.get_cron_job(&name),
            "getCronJobs" => Ok(this.cron_jobs.clone()),
            "deleteCronJob" => this.delete_cron_job(&name),
            "getIntervals" => Ok(this.names(true)),
            "getTimeouts" => Ok(this.names(false)),
            "deleteInterval" => this.delete_timer(true, &name),
            "deleteTimeout" => this.delete_timer(false, &name),
            "getInterval" | "getTimeout" => {
                let interval = method == "getInterval";
                match this.timer_index(interval, &name) {
                    None => Err(not_found(
                        if interval { "Interval" } else { "Timeout" },
                        &name,
                    )),
                    Some(index) => {
                        let timers = this.timers();
                        let list = if interval {
                            &timers.intervals
                        } else {
                            &timers.timeouts
                        };
                        match &list[index].1 {
                            Handle::Timeout(timeout) => Ok(timeout.clone()),
                            Handle::Id(_) => Err(Thrown::unsupported(format!(
                                "the `Timeout` object `{method}()` returns for a job of a decorator"
                            ))),
                        }
                    }
                }
            }
            "addCronJob" => this.add_job_value(&name, arg(&args, 1)),
            "addInterval" | "addTimeout" => {
                this.add_timer_value(method == "addInterval", &name, arg(&args, 1))
            }
            _ => return None,
        })
    }
}

/// The jobs the explorer registered, waiting to be mounted.
#[derive(Default)]
struct Registered {
    timeouts: Vec<(JsString, Job)>,
    intervals: Vec<(JsString, Job)>,
    crons: Vec<(JsString, Job)>,
    /// `initialDelay` timers not fired yet.
    initial_delays: Vec<u64>,
}

#[derive(Clone)]
struct Job {
    instance: Injected,
    mount: Mount,
}

/// `ScheduleExplorer` and `SchedulerOrchestrator` of one `ScheduleModule.forRoot()`.
pub struct Orchestrator {
    registry: Arc<Registry>,
    plan: Plan,
    registered: Mutex<Registered>,
}

fn random_name() -> Result<JsString, Thrown> {
    match js::random_uuid()? {
        Value::String(text) => Ok(text),
        _ => unreachable!("a UUID is a string"),
    }
}

impl Orchestrator {
    /// `new SchedulerOrchestrator(schedulerRegistry)`, with the program's jobs.
    pub fn construct(deps: &[Injected], plan: Plan) -> Result<Instance, Thrown> {
        Ok(Arc::new(Orchestrator {
            registry: di::dep::<Registry>(deps, 0),
            plan,
            registered: Mutex::new(Registered::default()),
        }))
    }

    fn registered(&self) -> MutexGuard<'_, Registered> {
        self.registered
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// `ScheduleExplorer.onModuleInit()`: `explore()`.
    pub fn explore(instance: &Instance) -> Result<Value, Thrown> {
        let this = di::cast::<Orchestrator>(instance);
        let plan = this.plan;
        let mut registered = this.registered();
        for (class, injected) in di::discovered_controllers_first() {
            for mount in plan.jobs.iter().filter(|m| m.class == class) {
                let job = Job {
                    instance: injected.clone(),
                    mount: *mount,
                };
                let (list, kind, name) = match mount.kind {
                    // `options.name || crypto.randomUUID()`
                    MountKind::Cron { name, .. } if plan.cron_jobs => (
                        &mut registered.crons,
                        "Cron Job",
                        name.filter(|n| !n.is_empty()),
                    ),
                    // `name = crypto.randomUUID()`, a default parameter: `''` stays.
                    MountKind::Interval { name, .. } if plan.intervals => {
                        (&mut registered.intervals, "Interval", name)
                    }
                    MountKind::Timeout { name, .. } if plan.timeouts => {
                        (&mut registered.timeouts, "Timeout", name)
                    }
                    _ => continue,
                };
                let name = match name {
                    Some(name) => JsString::from(name),
                    None => random_name()?,
                };
                if list.iter().any(|(n, _)| *n == name) {
                    return Err(duplicate(kind, &name));
                }
                list.push((name, job));
            }
        }
        Ok(Value::Undefined)
    }

    /// `SchedulerOrchestrator.onApplicationBootstrap()`: `mountTimeouts()`,
    /// `mountIntervals()`, `mountCron()`.
    pub fn mount(instance: &Instance) -> Result<Value, Thrown> {
        let this = di::cast::<Orchestrator>(instance);
        let (timeouts, intervals, crons) = {
            let registered = this.registered();
            (
                registered.timeouts.clone(),
                registered.intervals.clone(),
                registered.crons.clone(),
            )
        };
        for (interval, list) in [(false, timeouts), (true, intervals)] {
            for (name, job) in list {
                let (MountKind::Interval { ms, .. } | MountKind::Timeout { ms, .. }) =
                    job.mount.kind
                else {
                    continue;
                };
                let ms = timers::timeout_ms(&Value::Number(ms))?;
                let id = timers::callback(
                    ms,
                    interval,
                    false,
                    Arc::new(move || {
                        invoke(&job, Vec::new());
                    }),
                );
                this.registry.add_timer(interval, name, Handle::Id(id))?;
            }
        }
        for (name, job) in crons {
            let MountKind::Cron {
                source,
                zone,
                name: option_name,
                wait_for_completion,
                threshold,
                disabled,
                initial_delay,
                unref_timeout,
                release,
            } = job.mount.kind
            else {
                continue;
            };
            // `CronJob.from({ ...options, cronTime })`: `new CronTime(cronTime, timeZone,
            // utcOffset)`, which names the process zone as ICU does without either.
            let source = source.value();
            let (time_zone, utc_offset) = match zone {
                MountZone::System => (None, None),
                MountZone::Named(name) => (Some(name.value()), None),
                MountZone::UtcOffset(minutes) => (None, Some(minutes)),
            };
            let time = cron::CronTime::new(&source, time_zone.as_deref(), utc_offset, release)
                .map_err(|problem| match problem {
                    cron::CronProblem::Refused(message) => zone_problem(&source, &message),
                    other => job::problem(other),
                })?;
            let tick = job.clone();
            let cron_job = CronJob::new(
                time,
                option_name.map(str::to_owned),
                wait_for_completion,
                threshold,
                unref_timeout,
                Arc::new(move || invoke(&tick, vec![Value::Undefined])),
            );
            let delay = initial_delay.unwrap_or(0.0);
            // `start: !options.disabled && !options.initialDelay`: what `start()` throws (no
            // date within 8 years, which the build refuses for a constant expression) leaves
            // `CronJob.from()` and ends Nest's start.
            if !disabled && (delay == 0.0 || delay.is_nan()) {
                cron_job.start()?;
            }
            this.registry.add_cron_job(name.clone(), cron_job.value())?;
            if delay > 0.0 && !disabled {
                let registry = Arc::clone(&this.registry);
                let delayed = Arc::clone(&cron_job);
                let id = timers::callback(
                    timers::timeout_ms(&Value::Number(delay))?,
                    false,
                    false,
                    Arc::new(move || {
                        // Only the job still registered under this name starts.
                        // What `start()` throws escapes the timer's callback: an uncaught
                        // exception.
                        if registry
                            .registered(&name)
                            .is_some_and(|now| Arc::ptr_eq(&now, &delayed))
                            && let Err(thrown) = delayed.start()
                        {
                            timers::uncaught(thrown, false);
                        }
                    }),
                );
                this.registered().initial_delays.push(id);
            }
        }
        Ok(Value::Undefined)
    }

    /// `SchedulerOrchestrator.beforeApplicationShutdown()`: `clearTimeouts()`,
    /// `clearIntervals()`, then the promise of `closeCronJobs()`.
    pub fn shutdown(instance: &Instance) -> Result<Value, Thrown> {
        let this = di::cast::<Orchestrator>(instance);
        let registry = &this.registry;
        for interval in [false, true] {
            let names = {
                let timers = registry.timers();
                let list = if interval {
                    &timers.intervals
                } else {
                    &timers.timeouts
                };
                list.iter().map(|(n, _)| n.clone()).collect::<Vec<_>>()
            };
            for name in names {
                registry.delete_timer(interval, &Value::String(name))?;
            }
        }
        // `closeCronJobs()`
        for id in std::mem::take(&mut this.registered().initial_delays) {
            timers::cancel(id);
        }
        let names: Vec<Value> =
            registry.map(|table| table.entries().map(|(name, _)| name.clone()).collect());
        let mut completions = Vec::new();
        for name in names {
            let job = registry.get_cron_job(&name)?;
            if let Some(job) = CronJob::of(&job) {
                completions.push(job.stop());
            }
            registry.map(|table| table.delete(&name));
        }
        let all = js::promise_all(&Value::array(completions));
        Ok(js::async_fn(async move {
            js::await_value(all).await?;
            Ok(Value::Undefined)
        }))
    }
}

/// The package calls of cron's and luxon's objects the application makes and holds
/// (M17b): `cron.job` (`new CronJob(...)`), `cron.from` (`CronJob.from({...})`) and
/// `cron.time` (`new CronTime(...)`), each after the two switches of the cron release
/// the application imports (`repeatedHourFix`, `southernJumpFix`), and
/// `luxon.dateTime(dt, method)` (a `DateTime`'s methods).
pub fn call(function: &str, args: Vec<Value>) -> Outcome {
    let release = |args: &[Value]| cron::CronRelease {
        repeated_hour_fix: matches!(args.first(), Some(Value::Bool(true))),
        southern_jump_fix: matches!(args.get(1), Some(Value::Bool(true))),
    };
    let rest = args.get(2..).unwrap_or_default();
    match function {
        "cron.job" => job::construct(release(&args), rest),
        "cron.from" => job::from(release(&args), &arg(rest, 0)),
        "cron.time" => job::TimeValue::construct(release(&args), rest),
        "luxon.dateTime" => match args.get(1) {
            Some(Value::String(method)) => {
                datetime::call(&arg(&args, 0), &method.to_string_lossy())
            }
            _ => Err(Thrown::unsupported(
                "a `DateTime` call without its method".to_owned(),
            )),
        },
        other => Err(Thrown::unsupported(format!(
            "the package function `{other}`"
        ))),
    }
}

/// A zone the runtime cannot create the job with: cron's own error (a `CronError`, whose
/// `name` stays `Error`) where the build could not see it (it refuses the literal ones),
/// else a refusal (a zone ICU knows and the
/// bundled database lacks, a process zone that is not reproduced).
fn zone_problem(source: &str, message: &str) -> Thrown {
    if message == zone::INVALID_TIMEZONE || message == zone::INVALID_UTC_OFFSET {
        Thrown::exact_error(format!("Error: {message}"))
    } else {
        Thrown::unsupported(format!(
            "the time zone of the cron job '{source}' ({message})"
        ))
    }
}

/// One tick: Nest's wrapper of the method, an async function that logs what it throws.
fn invoke(job: &Job, args: Vec<Value>) -> Value {
    let instance = job.instance.clone();
    let method = job.mount.method;
    let kind = match job.mount.kind {
        MountKind::Cron { .. } => "@Cron",
        MountKind::Interval { .. } => "@Interval",
        MountKind::Timeout { .. } => "@Timeout",
    };
    js::async_fn(async move {
        let outcome = match di::call(&instance, method, "methodRef.call", args) {
            Ok(value) => js::await_value(value).await,
            Err(thrown) => Err(thrown),
        };
        if let Err(thrown) = outcome {
            log_error(kind, method, thrown);
        }
        Ok(Value::Undefined)
    })
}

/// `this.logger.error(error)` of `new Logger('Scheduler')`, through [`log::call`] as the
/// application's own line: refused (and said so on a line of the binary's own) where the
/// error's text is not reproduced.
fn log_error(kind: &str, method: &str, thrown: Thrown) {
    let thrown = Arc::new(thrown);
    let value = match &*thrown {
        Thrown::String(text) => Value::String(text.clone()),
        Thrown::Exit(_) => return,
        _ => Value::from_object(Object::caught(Arc::clone(&thrown))),
    };
    let logged = log::call(
        Level::Error,
        Some(&Value::str("Scheduler")),
        false,
        vec![value],
    );
    if logged.is_ok() {
        return;
    }
    match &*thrown {
        Thrown::Error(error) if !error.is_exact() => eprintln!(
            "nest-ultrafast: the {kind} job `{method}` threw an error whose text nest-ultrafast does not reproduce, so Nest's `ERROR [Scheduler]` line of it is not written (the runtime's own wording: `{}`)",
            error.text()
        ),
        other => eprintln!(
            "nest-ultrafast: the {kind} job `{method}` stopped: {}",
            other.report()
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn env_texts_read_the_variable_as_node_s_operators_do() {
        env::set("NU_SCHEDULE_TEST_SET", "0 0 * * * *");
        env::set("NU_SCHEDULE_TEST_EMPTY", "");
        let text = |name, or| MountText::Env {
            name,
            fallback: "fallback",
            or,
        };
        for or in [false, true] {
            assert_eq!(text("NU_SCHEDULE_TEST_SET", or).value(), "0 0 * * * *");
            assert_eq!(text("NU_SCHEDULE_TEST_UNSET", or).value(), "fallback");
        }
        // `'' ?? x` is `''`, `'' || x` is `x`.
        assert_eq!(text("NU_SCHEDULE_TEST_EMPTY", false).value(), "");
        assert_eq!(text("NU_SCHEDULE_TEST_EMPTY", true).value(), "fallback");
        assert_eq!(MountText::Constant("* * * * *").value(), "* * * * *");
    }
}
