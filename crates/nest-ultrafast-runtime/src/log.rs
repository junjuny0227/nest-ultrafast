//! Nest's logger, as far as the binary writes its lines.
//!
//! The binary does not print Nest's startup log (`[Nest] <pid>  - <date>     LOG
//! [NestFactory] ...`). Every other line of `@nestjs/common`'s `Logger` (an unknown
//! error in the `ExceptionsHandler`, an event listener that threw, a reply whose
//! `Content-Type` is not JSON, and the application's own `new Logger('Bootstrap').log()`
//! and `Logger.warn()` calls) is written to stderr as `nest-ultrafast: <LEVEL>
//! [<context>] <message>`, by [`write`].
//!
//! **What prints a line** follows `Logger` and `ConsoleLogger` of `@nestjs/common` 12:
//! the arguments of a call are read as `ConsoleLogger` reads them (a last string
//! argument is the context, a stack after an error's message, one line per remaining
//! message, [`call`]); `Logger.overrideLogger()` (the `logger` option of
//! `NestFactory.create()` and `app.useLogger()`, [`override_logger`]) sets the levels
//! or turns every line off; without levels set, `NEST_LOG_LEVEL` gives them, else every
//! level prints. With `bufferLogs` ([`start`]) the calls wait in a buffer, and run as
//! the logger then is when it is flushed ([`flush`]).
//!
//! **The application's own logger** (M15: `app.useLogger(app.get(AppLogger))`,
//! [`Setting::App`]) is an object of the application: `Logger` then passes every call
//! to its methods as `Logger` of `@nestjs/common` does (`log(message, ...params,
//! context)`; `debug`, `verbose` and `fatal` only when it has them), and so do Nest's
//! own lines, which the binary otherwise does not print: `Starting Nest application...`
//! (`NestFactory`), `InstanceLoader`'s (one module only: with more, their order is the
//! one in which Nest's injector settles its promises, which is not reproduced),
//! `RoutesResolver`'s and `RouterExplorer`'s (computed when the application is built,
//! [`set_route_lines`]) and `Nest application successfully started` (`NestApplication`).
//! What the object's methods throw is thrown where Nest's `Logger` call was.
//!
//! **Loggers of providers.** `new Logger(context)` held in a field of a provider or
//! controller (`private readonly logger = new Logger(Cats.name)`) writes through the
//! same [`call`] as the bootstrap's: the levels, the override and the buffer above
//! apply to it as to any `Logger`. `new Logger(context, { timestamp: true })` ends its
//! lines with ` +<ms>ms`, the time since any `ConsoleLogger` last printed a line
//! (`ConsoleLogger.lastTimestampAt`, one for the process). Nest's own startup lines,
//! which the binary does not print, count as printed lines there ([`nest_lines`]).
//!
//! **Lines written while a request runs.** A package may change those, as
//! `@nestjs/observe` patches `ConsoleLogger` so that every line written inside a
//! request ends with the request's trace id. It does so through one extension point:
//! a [`RequestHook`] (installed with [`set_request_hook`], once the package's module
//! starts) is asked for a [`RequestLog`] when each request arrives. The dispatcher
//! makes that the request's log while it runs the request ([`scope`]): from the body
//! parsers through the handler, its microtasks and the reply, and in every timer
//! callback the request's code schedules (Node's `AsyncLocalStorage` follows a
//! request into its timers the same way). [`write`] appends the request's
//! [`RequestLog::suffix`]; outside a request (startup, shutdown) there is none. The
//! core names no package.
//!
//! **Older releases** (M18, [`crate::releases`]). Below `@nestjs/common` 12.1.1
//! (`console_logger_1211`), `ConsoleLogger` writes `fatal` as `log` (no stack read; on
//! stdout in Nest, on stderr like every line here), `NEST_LOG_LEVEL` is not read (every level prints until levels are set), and each
//! `Logger` keeps the levels its own `ConsoleLogger` was made with when it was first
//! used (`registerLocalInstanceRef`): later `useLogger(levels)` and `logger` options do
//! not reach it ([`Snapshot`]). Below 12.2.0 (`logger_args`), `error()` tells a stack
//! from a context as 12.1.x does ([`old_stack_and_messages`]).

use std::{
    cell::RefCell,
    io::Write,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicI64, Ordering},
    },
    time::{SystemTime, UNIX_EPOCH},
};

use crate::{
    di::Injected,
    exception::Thrown,
    express::RequestHead,
    js::{self, Value},
    realm, releases,
};

/// A level of Nest's `LogLevel`, as its `ConsoleLogger` prints it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Verbose,
    Debug,
    Log,
    Warn,
    Error,
    Fatal,
}

/// `LOG_LEVELS`, in their order.
const LEVELS: [Level; 6] = [
    Level::Verbose,
    Level::Debug,
    Level::Log,
    Level::Warn,
    Level::Error,
    Level::Fatal,
];

impl Level {
    pub fn as_str(self) -> &'static str {
        match self {
            Level::Verbose => "VERBOSE",
            Level::Debug => "DEBUG",
            Level::Log => "LOG",
            Level::Warn => "WARN",
            Level::Error => "ERROR",
            Level::Fatal => "FATAL",
        }
    }

    /// The name in `LogLevel`: `log`, `warn`, ...
    pub fn name(self) -> &'static str {
        match self {
            Level::Verbose => "verbose",
            Level::Debug => "debug",
            Level::Log => "log",
            Level::Warn => "warn",
            Level::Error => "error",
            Level::Fatal => "fatal",
        }
    }

    fn from_name(name: &str) -> Option<Level> {
        LEVELS.into_iter().find(|level| level.name() == name)
    }

    /// `LOG_LEVEL_VALUES`
    fn value(self) -> u8 {
        LEVELS
            .iter()
            .position(|level| *level == self)
            .unwrap_or_default() as u8
    }

    /// `error` and `fatal` read a stack after the message.
    fn reads_stack(self) -> bool {
        matches!(self, Level::Error | Level::Fatal)
    }
}

/// `isLogLevelEnabled(level, levels)`: a level in the list, or one at least as high as
/// the highest level of the list.
fn enabled_in(level: Level, levels: &[Level]) -> bool {
    if levels.is_empty() {
        return false;
    }
    if levels.contains(&level) {
        return true;
    }
    let highest = levels.iter().map(|l| l.value()).max().unwrap_or_default();
    level.value() >= highest
}

/// What `Logger.overrideLogger()` gets.
#[derive(Clone, Debug)]
pub enum Setting {
    /// An array of levels.
    Levels(Vec<Level>),
    /// `false`
    Disabled,
    /// `new Logger(context)` of `@nestjs/common`.
    Logger(Option<String>),
    /// An object of the application (a provider: `app.get(AppLogger)`), whose methods
    /// get every line.
    App(Value),
}

/// `Logger.staticInstanceRef`.
#[derive(Clone, Debug)]
enum Target {
    /// Nest's default `ConsoleLogger`.
    Default,
    /// `undefined`: `logger: false` or `app.useLogger(false)`. No line prints.
    Disabled,
    /// A `Logger` of `@nestjs/common` with this context: the static methods call its
    /// own.
    Logger(Option<String>),
    /// The application's own logger.
    App(Value),
}

impl Target {
    fn disabled(&self) -> bool {
        matches!(self, Target::Disabled)
    }
}

/// One call of a `Logger` method, as the buffer keeps it.
#[derive(Clone, Debug)]
enum Call {
    /// `logger.<level>(...args)` of a `Logger` with this context (`None`: none) and
    /// its `timestamp` option.
    Instance {
        context: Option<String>,
        timestamp: bool,
        level: Level,
        args: Vec<Value>,
    },
    /// The static `Logger.<level>(...args)`.
    Static { level: Level, args: Vec<Value> },
    /// A `LOG` line of Nest's own (`new Logger(context, { timestamp: true })` of
    /// `NestFactory`, `RoutesResolver`, `RouterExplorer`, `NestApplication`), which the
    /// binary does not print with Nest's `ConsoleLogger`: printed or not, it decides
    /// whether a later timestamped line shows the time since the last one, and the first
    /// (`Starting Nest application...`) is where Nest's logger first reads its levels.
    /// The application's own logger gets it; `None`: a line the build did not compute,
    /// which only Nest's `ConsoleLogger` may get.
    Nest {
        context: String,
        message: Option<String>,
    },
    /// `InstanceLoader`'s lines, `<module> dependencies initialized`: the modules, in
    /// the container's order.
    Modules { names: Vec<String> },
}

struct State {
    target: Target,
    /// `Logger.logLevels`
    levels: Option<Vec<Level>>,
    /// `getDefaultLogLevels()`, once read.
    defaults: Option<Vec<Level>>,
    /// The calls waiting for a flush (`Logger.isBufferAttached`).
    buffer: Option<Vec<Call>>,
    /// Below `@nestjs/common` 12.1.1: the levels each `Logger`'s own `ConsoleLogger`
    /// was made with, at its first call ([`Snapshot`]).
    instances: Vec<(LoggerKey, Vec<Level>)>,
    /// The same for the `new Logger(context)` that `useLogger()` made the static logger.
    target_levels: Option<Vec<Level>>,
}

static STATE: Mutex<State> = Mutex::new(State {
    target: Target::Default,
    levels: None,
    defaults: None,
    buffer: None,
    instances: Vec::new(),
    target_levels: None,
});

/// A `Logger` as the binary tells them apart: its context and `timestamp` option.
type LoggerKey = (Option<String>, bool);

/// What `ConsoleLogger` prints of a call's arguments: the messages, the context, a stack.
type Read = (Vec<Value>, Option<String>, Option<Value>);

/// Which `ConsoleLogger` a `Logger`'s call reaches (`localInstance`), for its levels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Snapshot {
    /// The `Logger`'s own, made at its first call (`registerLocalInstanceRef`): from
    /// `@nestjs/common` 12.1.1 it follows `Logger.logLevels` when they change, before it
    /// keeps the levels it was made with. The binary tells `Logger`s apart by their
    /// context and `timestamp` option.
    Own,
    /// The own one of the `new Logger(context)` set as the static logger: the static
    /// `Logger.<level>()` calls go through it.
    Target,
}

fn state() -> std::sync::MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// `NestFactory.create(M, { logger, bufferLogs })`: the logger is overridden, the buffer
/// attached, and Nest logs its first line (which reads the levels, or waits in the
/// buffer). Only `init()` (by `app.listen()`) and `app.flushLogs()` flush: an HTTP
/// application's `useLogger()` does not (`flushLogsOnOverride()` is
/// `createApplicationContext()`'s).
pub fn start(logger: Option<Setting>, buffer_logs: bool) -> Result<(), Thrown> {
    if let Some(setting) = logger {
        apply(&mut state(), setting);
    }
    if buffer_logs {
        state().buffer = Some(Vec::new());
    }
    nest_line(
        "NestFactory",
        Some("Starting Nest application...".to_owned()),
    )
}

/// One of Nest's own `LOG` lines ([`Call::Nest`]).
fn nest_line(context: &str, message: Option<String>) -> Result<(), Thrown> {
    let call = Call::Nest {
        context: context.to_owned(),
        message,
    };
    if buffered(&call) {
        return Ok(());
    }
    run(call)
}

/// `InstanceLoader`'s lines, once every instance of these modules (in the container's
/// order) is created.
pub fn nest_modules(names: Vec<String>) -> Result<(), Thrown> {
    let call = Call::Modules { names };
    if buffered(&call) {
        return Ok(());
    }
    run(call)
}

/// The lines `RoutesResolver` and `RouterExplorer` write when `init()` mounts the
/// routes, in their order (context, message), as the build computed them for an
/// application with its own logger.
static ROUTE_LINES: Mutex<Option<Vec<(String, String)>>> = Mutex::new(None);

/// Sets [`ROUTE_LINES`], before the application starts.
pub fn set_route_lines(lines: Vec<(String, String)>) {
    *ROUTE_LINES.lock().unwrap_or_else(PoisonError::into_inner) = Some(lines);
}

/// `RoutesResolver`'s and `RouterExplorer`'s lines (the application has
/// controllers), before the `onModuleInit` hooks.
pub fn nest_routes(controllers: bool) -> Result<(), Thrown> {
    let lines = ROUTE_LINES
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    match lines {
        Some(lines) => {
            for (context, message) in lines {
                nest_line(&context, Some(message))?;
            }
            Ok(())
        }
        None if controllers => nest_line("RoutesResolver", None),
        None => Ok(()),
    }
}

/// `Nest application successfully started`, after the hooks.
pub fn nest_ready() -> Result<(), Thrown> {
    nest_line(
        "NestApplication",
        Some("Nest application successfully started".to_owned()),
    )
}

/// `Logger.overrideLogger(setting)`.
fn apply(state: &mut State, setting: Setting) {
    match setting {
        Setting::Levels(levels) => state.levels = Some(levels),
        Setting::Disabled => state.target = Target::Disabled,
        Setting::Logger(context) => {
            // A new `Logger`: its own `ConsoleLogger` is made at its first call.
            state.target_levels = None;
            state.target = Target::Logger(context);
        }
        Setting::App(value) => state.target = Target::App(value),
    }
}

/// `createApplicationContext()`'s `flushLogsOnOverride()`: from now on
/// [`override_logger`] flushes the buffer (an HTTP application's `useLogger()` does not).
static FLUSH_ON_OVERRIDE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Sets [`FLUSH_ON_OVERRIDE`], when a standalone application context is created.
pub fn flush_logs_on_override() {
    FLUSH_ON_OVERRIDE.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// `app.useLogger(setting)`: `Logger.overrideLogger(setting)`. Levels also go to the
/// application's own logger, `staticInstanceRef?.setLogLevels?.(levels)`. On a
/// standalone application context, then `this.flushLogs()` ([`flush_logs_on_override`]).
pub fn override_logger(setting: Setting) -> Result<(), Thrown> {
    let levels = match &setting {
        Setting::Levels(levels) => Some(levels.clone()),
        _ => None,
    };
    let target = {
        let mut state = state();
        apply(&mut state, setting);
        state.target.clone()
    };
    if let (Some(levels), Target::App(logger)) = (levels, target) {
        let names = levels.iter().map(|l| Value::str(l.name())).collect();
        app_method(&logger, "setLogLevels", vec![Value::array(names)], true)?;
    }
    if FLUSH_ON_OVERRIDE.load(std::sync::atomic::Ordering::Relaxed) {
        flush()?;
    }
    Ok(())
}

/// `Logger.flush()`: the buffered calls run, in order, as the logger is now. A call
/// that throws ends the flush there (the rest of the buffer is dropped, as Nest's
/// `forEach` leaves `logBuffer` as it was but detached).
pub fn flush() -> Result<(), Thrown> {
    let calls = state().buffer.take().unwrap_or_default();
    for call in calls {
        run(call)?;
    }
    Ok(())
}

/// A `Logger` call of the application: `logger.<level>(...args)` of `new
/// Logger(context, { timestamp })` (`context` given), or the static
/// `Logger.<level>(...args)` (`timestamp` false). The arguments are primitive values,
/// a caught error (printed as `util.inspect` prints it, without V8's stack frames) or
/// `e.stack` of one (`logger.error(message, e.stack)`, printed as the stack without its
/// frames): the build refuses others, and a value that is none at run time, or an error
/// whose text is not reproduced, is refused here.
pub fn call(
    level: Level,
    context: Option<&Value>,
    timestamp: bool,
    args: Vec<Value>,
) -> Result<Value, Thrown> {
    for arg in &args {
        if is_primitive(arg) {
            continue;
        }
        if let Some(thrown) = error_of(arg) {
            if thrown.printed().is_some() {
                continue;
            }
            return Err(Thrown::unsupported(js::inspect::not_printed(&thrown)));
        }
        return Err(Thrown::unsupported(format!(
            "a `Logger` argument that is no string, number or boolean ({})",
            js::inspect::inspect(arg).to_string_lossy()
        )));
    }
    let call = match context {
        Some(context) => Call::Instance {
            context: context_of(context),
            timestamp,
            level,
            args,
        },
        None => Call::Static { level, args },
    };
    if !buffered(&call) {
        run(call)?;
    }
    Ok(Value::Undefined)
}

/// The context of `new Logger(context)`: `this.context ? ...` reads it as a boolean.
pub fn context_of(value: &Value) -> Option<String> {
    match value {
        Value::String(text) if !text.units().is_empty() => Some(text.to_string_lossy()),
        _ => None,
    }
}

/// The error of a caught value or of its `e.stack`.
pub(crate) fn error_of(value: &Value) -> Option<Arc<Thrown>> {
    match value {
        Value::Object(object) => {
            let object = object.borrow();
            object.thrown().or(object.stack_of()).cloned()
        }
        _ => None,
    }
}

/// The text `e.stack` holds before V8's frames, for `e.stack` of a caught error.
fn stack_text(value: &Value) -> Option<String> {
    match value {
        Value::Object(object) => object.borrow().stack_of().and_then(|thrown| thrown.text()),
        _ => None,
    }
}

/// Whether `e.stack` is of an error the application's own `new Error(...)` made (its
/// first V8 frame is the application's code, with a `line:column`).
fn stack_app_made(value: &Value) -> bool {
    match value {
        Value::Object(object) => object.borrow().stack_of().is_some_and(
            |thrown| matches!(thrown.as_ref(), Thrown::Error(error) if error.is_app_made()),
        ),
        _ => false,
    }
}

fn is_primitive(value: &Value) -> bool {
    matches!(
        value,
        Value::Undefined | Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_)
    )
}

/// `WrapBuffer`: with the buffer attached, the call waits in it.
fn buffered(call: &Call) -> bool {
    match &mut state().buffer {
        Some(buffer) => {
            buffer.push(call.clone());
            true
        }
        None => false,
    }
}

/// One line of Nest's logger (`Logger.error(message)` of a `new Logger(context)`),
/// written while a request runs or the application stops: what the application's own
/// logger throws then is not reproduced (Nest's handler would fail with it), the
/// binary says so on stderr.
pub fn nest(level: Level, context: &str, message: &str) {
    nest_call(level, context, vec![Value::str(message)]);
}

/// `logger.error(err)` of Nest's `new Logger(context)` for an error that is no
/// HttpException (`RouterResponseController` for an event stream's error, M20): as
/// [`nest_exception`] prints it under `context`.
pub fn nest_error(context: &str, text: &str) {
    let app_logger = {
        let state = state();
        matches!(state.target, Target::App(_)) && state.buffer.is_none()
    };
    if app_logger {
        let _ = writeln!(
            std::io::stderr().lock(),
            "nest-ultrafast: Nest's `{context}` entry for `{}` is not reproduced with the application's own logger, which Nest gives the error object",
            text.lines().next().unwrap_or_default()
        );
        return;
    }
    nest(Level::Error, context, text);
}

/// `logger.error(err)` of Nest's `new Logger(context)` for any error, given to the
/// application's own logger, too: an error whose text is Node's is printed, or handed over,
/// as the application's own `logger.error(err)` would be.
pub fn nest_caught(context: &str, thrown: &Thrown) {
    if thrown.printed().is_some() {
        let error = crate::exception::caught(thrown.clone());
        return nest_call(Level::Error, context, vec![error]);
    }
    nest(Level::Error, context, &thrown.report());
}

/// `logger.log(message)` of Nest's own `new Logger(context, { timestamp: true })` while the
/// application starts ([`Call::Nest`]).
pub fn nest_own(context: &str, message: String) -> Result<(), Thrown> {
    nest_line(context, Some(message))
}

/// `BaseExceptionFilter.logger.error(exception)` of an error that is no HttpException:
/// `ConsoleLogger` prints its text (as [`nest`]); the application's own logger would
/// get the error object itself, which is not reproduced: the binary says so on stderr
/// instead of calling it (docs/diagnostics.md#known-differences).
pub fn nest_exception(text: &str) {
    nest_error("ExceptionsHandler", text);
}

/// `ExceptionHandler.logger.error(exception)` of Nest's `ExceptionsZone` (a failed
/// `NestFactory.create()` or method of the application): the binary writes its own
/// `line` about the error, as for any failed start (Nest's entry is the error's V8
/// text and stack). The application's own logger would get the error object itself,
/// which is not reproduced: the binary says so on stderr
/// (docs/diagnostics.md#known-differences).
pub fn exception_handler(line: &str) {
    let app_logger = matches!(state().target, Target::App(_));
    let mut stderr = std::io::stderr().lock();
    if app_logger {
        let _ = writeln!(
            stderr,
            "nest-ultrafast: Nest's `ExceptionHandler` entry is not reproduced with the application's own logger, which Nest gives the error object"
        );
    }
    let _ = writeln!(stderr, "nest-ultrafast: {line}");
}

/// `Logger.error(message, stack)`: the line, then `stack` on the lines after it.
pub fn nest_with_stack(level: Level, context: &str, message: &str, stack: &str) {
    nest_call(level, context, vec![Value::str(message), Value::str(stack)]);
}

fn nest_call(level: Level, context: &str, args: Vec<Value>) {
    let call = Call::Instance {
        context: Some(context.to_owned()),
        timestamp: false,
        level,
        args,
    };
    if buffered(&call) {
        return;
    }
    if let Err(thrown) = run(call) {
        let _ = writeln!(
            std::io::stderr().lock(),
            "nest-ultrafast: the application's logger threw {} while Nest wrote a `{context}` line: not reproduced",
            thrown.report()
        );
    }
}

/// A `Logger` method, after the buffer: `Logger` passes the call on to a
/// `ConsoleLogger` (its own, with its context, or the default one), to the
/// application's own logger, or to nothing.
fn run(call: Call) -> Result<(), Thrown> {
    let target = state().target.clone();
    match call {
        Call::Nest { context, message } => match target {
            Target::App(logger) => {
                let message = message.ok_or_else(|| {
                    Thrown::unsupported(format!(
                        "Nest's `{context}` lines for the application's own logger, which the build did not compute"
                    ))
                })?;
                app_call(
                    &logger,
                    Level::Log,
                    vec![Value::str(&message), Value::str(&context)],
                )
            }
            _ => {
                mark_nest_line(&target, &context);
                Ok(())
            }
        },
        Call::Modules { names } => match target {
            Target::App(logger) => {
                let [name] = names.as_slice() else {
                    return Err(Thrown::unsupported(format!(
                        "`InstanceLoader`'s lines for the application's own logger with {} modules: Nest writes them in the order its injector settles each module's promises, which is not reproduced",
                        names.len()
                    )));
                };
                app_call(
                    &logger,
                    Level::Log,
                    vec![
                        Value::str(&format!("{name} dependencies initialized")),
                        Value::str("InstanceLoader"),
                    ],
                )
            }
            _ => {
                if !names.is_empty() {
                    mark_nest_line(&target, "InstanceLoader");
                }
                Ok(())
            }
        },
        Call::Instance {
            context,
            timestamp,
            level,
            args,
        } => instance(target, context, timestamp, level, args, Snapshot::Own),
        Call::Static { level, args } => match target {
            Target::Disabled => Ok(()),
            Target::Default => console(&levels(), None, false, level, args),
            // `staticInstanceRef.log(...)`: that logger's own method.
            Target::Logger(context) => instance(
                Target::Logger(context.clone()),
                context,
                false,
                level,
                args,
                Snapshot::Target,
            ),
            Target::App(logger) => app_call(&logger, level, args),
        },
    }
}

/// A line of Nest's own (`new Logger(context, { timestamp: true })`) that Nest's
/// `ConsoleLogger` prints (and the binary does not): it is the last printed line now.
fn mark_nest_line(target: &Target, context: &str) {
    if !target.disabled()
        && enabled_in(
            Level::Log,
            &instance_levels(&Some(context.to_owned()), true, Snapshot::Own),
        )
    {
        mark_printed();
    }
}

/// The levels the `ConsoleLogger` of a `Logger` (with `context` and the `timestamp`
/// option) prints: from `@nestjs/common` 12.1.1 [`levels`]; before, those
/// `Logger.logLevels` held when that `ConsoleLogger` was made, at the `Logger`'s first
/// call (every level when none were set: `NEST_LOG_LEVEL` is not read).
fn instance_levels(context: &Option<String>, timestamp: bool, snapshot: Snapshot) -> Vec<Level> {
    if releases::get().console_logger_1211 {
        return levels();
    }
    made_with(&mut state(), context, timestamp, snapshot)
}

/// [`instance_levels`] below `@nestjs/common` 12.1.1: the levels the `Logger`'s own
/// `ConsoleLogger` was made with, made now (with `Logger.logLevels`, or every level) at
/// its first call.
fn made_with(
    state: &mut State,
    context: &Option<String>,
    timestamp: bool,
    snapshot: Snapshot,
) -> Vec<Level> {
    let made = state.levels.clone().unwrap_or_else(|| LEVELS.to_vec());
    match snapshot {
        Snapshot::Target => state.target_levels.get_or_insert(made).clone(),
        Snapshot::Own => {
            if let Some((_, levels)) = state
                .instances
                .iter()
                .find(|((c, t), _)| c == context && *t == timestamp)
            {
                return levels.clone();
            }
            state
                .instances
                .push(((context.clone(), timestamp), made.clone()));
            made
        }
    }
}

/// `Logger.prototype.<level>` of a `Logger` with `context`: the context is appended to
/// the arguments (`error` without other arguments gets `undefined` first), and its
/// own `ConsoleLogger` (`localInstance`) prints them, unless the logger is disabled;
/// with the application's own logger set, that logger's method gets them.
fn instance(
    target: Target,
    context: Option<String>,
    timestamp: bool,
    level: Level,
    mut args: Vec<Value>,
    snapshot: Snapshot,
) -> Result<(), Thrown> {
    if target.disabled() {
        return Ok(());
    }
    if let Some(context) = &context {
        // `error` (not `fatal`): `(optionalParams.length ? optionalParams : [undefined])`.
        if level == Level::Error && args.len() == 1 {
            args.push(Value::Undefined);
        }
        args.push(Value::str(context));
    }
    if let Target::App(logger) = target {
        return app_call(&logger, level, args);
    }
    let levels = instance_levels(&context, timestamp, snapshot);
    console(&levels, context, timestamp, level, args)
}

/// `localInstance?.<level>(...args)` on the application's own logger: `debug`,
/// `verbose` and `fatal` are called only when it has them (`?.`).
fn app_call(logger: &Value, level: Level, args: Vec<Value>) -> Result<(), Thrown> {
    let optional = matches!(level, Level::Debug | Level::Verbose | Level::Fatal);
    app_method(logger, level.name(), args, optional)
}

/// `logger.<method>(...args)` of the application's own logger (`optional`: nothing
/// when it has no such method). What it returns is not used.
fn app_method(
    logger: &Value,
    method: &str,
    args: Vec<Value>,
    optional: bool,
) -> Result<(), Thrown> {
    let injected = match logger {
        Value::Object(object) => object.borrow().injected_instance().cloned(),
        _ => None,
    };
    let Some(Injected::Object { instance, dispatch }) = injected else {
        return Err(Thrown::unsupported(
            "an application logger that is no object of a class of the application".to_owned(),
        ));
    };
    // Nest calls it where it logs: in the application's code, or in Nest's own steps.
    let _realm = realm::enter();
    match dispatch
        .as_ref()
        .and_then(|dispatch| dispatch(&instance, method, args))
    {
        Some(outcome) => outcome.map(|_| ()),
        None if optional => Ok(()),
        None => Err(Thrown::unsupported(format!(
            "an application logger without a `{method}()` method"
        ))),
    }
}

/// The levels that print: `Logger.logLevels`, else `getDefaultLogLevels()` (read once,
/// with its warning about an invalid `NEST_LOG_LEVEL`).
fn levels() -> Vec<Level> {
    let (levels, warning) = {
        let mut state = state();
        if let Some(levels) = &state.levels {
            return levels.clone();
        }
        if let Some(defaults) = &state.defaults {
            return defaults.clone();
        }
        let (defaults, warning) = default_levels();
        state.defaults = Some(defaults.clone());
        (defaults, warning)
    };
    if let Some(warning) = warning {
        // The first `ConsoleLogger` to read the levels warns: `NestFactory`'s, whose
        // line is the first of the process, so it shows no time either way.
        write(Level::Warn, Some("ConsoleLogger"), &warning, false);
    }
    levels
}

/// `getDefaultLogLevels()`: `NEST_LOG_LEVEL` (`getEnvLogLevels`, `filterLogLevels`), or
/// every level, with a warning when the variable is set to something else. Below
/// `@nestjs/common` 12.1.1, every level (`DEFAULT_LOG_LEVELS`): the variable is not read.
fn default_levels() -> (Vec<Level>, Option<String>) {
    if !releases::get().console_logger_1211 {
        return (LEVELS.to_vec(), None);
    }
    let Some(raw) = crate::env::var("NEST_LOG_LEVEL") else {
        return (LEVELS.to_vec(), None);
    };
    let value = raw.replace(' ', "");
    if value.is_empty() {
        return (LEVELS.to_vec(), None);
    }
    let lower = value.to_lowercase();
    let valid = match lower.strip_prefix('>') {
        Some(rest) => Level::from_name(rest.strip_prefix('=').unwrap_or(rest)).is_some(),
        None => lower
            .split(',')
            .all(|name| Level::from_name(name).is_some()),
    };
    if !valid {
        return (
            LEVELS.to_vec(),
            Some(format!(
                "Invalid NEST_LOG_LEVEL value \"{raw}\". Expected a log level (\"warn\"), a comma-separated list (\"warn,error\") or a threshold (\">=warn\"). Every log level is enabled instead."
            )),
        );
    }
    let levels = match lower.strip_prefix('>') {
        Some(rest) => {
            let (or_equal, name) = match rest.strip_prefix('=') {
                Some(name) => (true, name),
                None => (false, rest),
            };
            let index = LEVELS
                .iter()
                .position(|level| Some(*level) == Level::from_name(name))
                .unwrap_or_default();
            LEVELS[if or_equal { index } else { index + 1 }..].to_vec()
        }
        None => lower.split(',').filter_map(Level::from_name).collect(),
    };
    (levels, None)
}

/// `ConsoleLogger.prototype.<level>(...args)` of a `ConsoleLogger` with `levels`,
/// `own_context` and the `timestamp` option: nothing unless the level is enabled; else
/// the messages, each on its line, then a stack on stderr. Below `@nestjs/common`
/// 12.1.1, `fatal` reads no stack (it is `log`'s code on stdout); below 12.2.0, `error()`
/// reads its arguments as 12.1.x does ([`old_stack_and_messages`]), which refuses what
/// would print V8's stack frames.
fn console(
    levels: &[Level],
    own_context: Option<String>,
    timestamp: bool,
    level: Level,
    args: Vec<Value>,
) -> Result<(), Thrown> {
    if !enabled_in(level, levels) {
        return Ok(());
    }
    let releases = releases::get();
    let reads_stack =
        level.reads_stack() && (level == Level::Error || releases.console_logger_1211);
    let printed = if !reads_stack {
        let (messages, context) = context_and_messages(own_context, args);
        (messages, context, None)
    } else if releases.logger_args {
        context_stack_and_messages(own_context, args)
    } else {
        old_stack_and_messages(own_context, args)?
    };
    let (messages, context, stack) = printed;
    for message in &messages {
        write(level, context.as_deref(), &stringify(message), timestamp);
    }
    // `printStackTrace(stack)`: only a non-empty one; `e.stack` without V8's frames.
    let stack = match &stack {
        Some(Value::String(stack)) if !stack.units().is_empty() => Some(stack.to_utf8()),
        Some(other) => stack_text(other).map(String::into_bytes),
        None => None,
    };
    if let Some(mut out) = stack {
        out.push(b'\n');
        let _ = std::io::stderr().lock().write_all(&out);
    }
    Ok(())
}

/// `getContextAndMessagesToPrint(args)`: a last string argument is the context (with
/// more than one argument).
fn context_and_messages(
    own_context: Option<String>,
    mut args: Vec<Value>,
) -> (Vec<Value>, Option<String>) {
    if args.len() <= 1 {
        return (args, own_context);
    }
    match args.last() {
        Some(Value::String(context)) => {
            let context = context.to_string_lossy();
            args.pop();
            (args, Some(context))
        }
        _ => (args, own_context),
    }
}

/// `getContextAndStackAndMessagesToPrint(args)`: as [`context_and_messages`], with a
/// stack: the second of two arguments when it looks like one (or is `undefined`), a
/// last argument that looks like one, or else the last message when it is a string or
/// `undefined`.
fn context_stack_and_messages(
    own_context: Option<String>,
    mut args: Vec<Value>,
) -> (Vec<Value>, Option<String>, Option<Value>) {
    if args.len() == 1 {
        let (messages, context) = context_and_messages(own_context, args);
        return (messages, context, None);
    }
    if args.len() == 2 {
        if is_stack_format(&args[1]) || matches!(args[1], Value::Undefined) {
            let stack = args.pop();
            return (args, own_context, stack);
        }
        let (messages, context) = context_and_messages(own_context, args);
        return (messages, context, None);
    }
    if args.last().is_some_and(is_stack_format) {
        let stack = args.pop();
        let (messages, context) = context_and_messages(own_context, args);
        return (messages, context, stack);
    }
    let (mut messages, context) = context_and_messages(own_context, args);
    if messages.len() <= 1 {
        return (messages, context, None);
    }
    match messages.last() {
        Some(last) if matches!(last, Value::String(_) | Value::Undefined) || is_stack(last) => {
            let stack = messages.pop();
            (messages, context, stack)
        }
        _ => (messages, context, None),
    }
}

/// `e.stack` of a caught error, whose frames make it match `isStackFormat`.
fn is_stack(value: &Value) -> bool {
    stack_text(value).is_some()
}

/// `isStackFormat(value)`: a string that matches `/\n[ \t]+at .+:\d+:\d+/`.
fn is_stack_format(value: &Value) -> bool {
    if is_stack(value) {
        return true;
    }
    let Value::String(text) = value else {
        return false;
    };
    let text: Vec<char> = text.to_string_lossy().chars().collect();
    let terminator = |c: char| matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}');
    for (i, c) in text.iter().enumerate() {
        if *c != '\n' {
            continue;
        }
        let mut j = i + 1;
        while j < text.len() && matches!(text[j], ' ' | '\t') {
            j += 1;
        }
        if j == i + 1 || !text[j..].starts_with(&['a', 't', ' ']) {
            continue;
        }
        // `.+:\d+:\d+` on the rest of the line.
        let start = j + 3;
        let end = text[start..]
            .iter()
            .position(|c| terminator(*c))
            .map_or(text.len(), |p| start + p);
        let line = &text[start..end];
        for p in 1..line.len() {
            if line[p] != ':' {
                continue;
            }
            let digits = line[p + 1..]
                .iter()
                .take_while(|c| c.is_ascii_digit())
                .count();
            let after = p + 1 + digits;
            if digits > 0
                && line.get(after) == Some(&':')
                && line.get(after + 1).is_some_and(char::is_ascii_digit)
            {
                return true;
            }
        }
    }
    false
}

/// `getContextAndStackAndMessagesToPrint(args)` of `@nestjs/common` below 12.2.0: no
/// case for one argument (a lone stack prints as the stack alone), a second of two
/// arguments is a stack only when it looks like one (`undefined` is a message), and
/// [`old_stack_format`]. A caught error's `e.stack` is a string to Nest: where it would
/// be the context or a message, its V8 frames would be printed, which is refused.
fn old_stack_and_messages(own_context: Option<String>, args: Vec<Value>) -> Result<Read, Thrown> {
    let read = old_read(own_context, args)?;
    if read.0.iter().any(is_stack) {
        return Err(Thrown::unsupported(
            "`e.stack` of a caught error as a message of a `Logger` line: Nest's `ConsoleLogger` before @nestjs/common 12.2.0 prints it with its V8 stack frames, which nest-ultrafast does not reproduce".to_owned(),
        ));
    }
    Ok(read)
}

/// [`old_stack_and_messages`] before its check of the messages.
fn old_read(own_context: Option<String>, mut args: Vec<Value>) -> Result<Read, Thrown> {
    if args.len() == 2 {
        if old_stack_format(&args[1])? {
            let stack = args.pop();
            return Ok((args, own_context, stack));
        }
        let (messages, context) = old_context_and_messages(own_context, args)?;
        return Ok((messages, context, None));
    }
    if let Some(last) = args.last()
        && old_stack_format(last)?
    {
        let stack = args.pop();
        let (messages, context) = old_context_and_messages(own_context, args)?;
        return Ok((messages, context, stack));
    }
    let (mut messages, context) = old_context_and_messages(own_context, args)?;
    if messages.len() <= 1 {
        return Ok((messages, context, None));
    }
    match messages.last() {
        Some(last) if matches!(last, Value::String(_) | Value::Undefined) || is_stack(last) => {
            let stack = messages.pop();
            Ok((messages, context, stack))
        }
        _ => Ok((messages, context, None)),
    }
}

/// [`context_and_messages`] as Nest below `@nestjs/common` 12.2.0 meets it: a caught
/// error's `e.stack` is a string there, so it can be the context (the line would print
/// V8's frames): refused.
fn old_context_and_messages(
    own_context: Option<String>,
    args: Vec<Value>,
) -> Result<(Vec<Value>, Option<String>), Thrown> {
    if args.len() > 1 && args.last().is_some_and(is_stack) {
        return Err(Thrown::unsupported(
            "`e.stack` of a caught error as the context of a `Logger` line: Nest's `ConsoleLogger` before @nestjs/common 12.2.0 reads it so when it does not look like a stack to it, and prints its V8 stack frames, which nest-ultrafast does not reproduce".to_owned(),
        ));
    }
    Ok(context_and_messages(own_context, args))
}

/// A first V8 stack frame with a position, and one of a built-in without one.
const FRAME: &str = "\n    at f (/a.js:1:1)";
const BUILTIN_FRAME: &str = "\n    at JSON.parse (<anonymous>)";

/// `isStackFormat(value)` of `@nestjs/common` below 12.2.0: a string (or `undefined`,
/// which reads as `"undefined"`) that matches `/^(.)+\n\s+at .+:\d+:\d+/`. For `e.stack`
/// of a caught error, its text followed by V8's frames: where the answer depends on
/// whether the first frame shows a `line:column` (the text is one line), that is taken
/// for an error V8 did not make itself and for one the application made (`new
/// TypeError(...)`: its first frame is the application's code); for a `TypeError`,
/// `RangeError`, `SyntaxError`, ... a built-in threw (its frame is `at JSON.parse
/// (<anonymous>)`), or that a package or the runtime made, it is refused.
fn old_stack_format(value: &Value) -> Result<bool, Thrown> {
    if let Some(text) = stack_text(value) {
        let framed = old_stack_regex(&format!("{text}{FRAME}"));
        if framed == old_stack_regex(&format!("{text}{BUILTIN_FRAME}{FRAME}"))
            || stack_app_made(value)
        {
            return Ok(framed);
        }
        let name = text.split([':', '\n']).next().unwrap_or_default();
        if NATIVE_ERRORS.contains(&name) {
            return Err(Thrown::unsupported(format!(
                "`e.stack` of a `{name}` in a `Logger` line: whether Nest's `ConsoleLogger` before @nestjs/common 12.2.0 reads it as a stack depends on V8's first stack frame, which nest-ultrafast does not know"
            )));
        }
        return Ok(framed);
    }
    Ok(match value {
        Value::String(text) => old_stack_regex(&text.to_string_lossy()),
        _ => false,
    })
}

/// The error classes V8's built-ins throw.
const NATIVE_ERRORS: [&str; 7] = [
    "TypeError",
    "RangeError",
    "SyntaxError",
    "URIError",
    "ReferenceError",
    "EvalError",
    "AggregateError",
];

/// `/^(.)+\n\s+at .+:\d+:\d+/.test(text)`: the first line is not empty and ends with a
/// `\n`, then white space (JavaScript's `\s`, across lines) and `at ` and, on that line,
/// `.+:\d+:\d+`.
fn old_stack_regex(text: &str) -> bool {
    let text: Vec<char> = text.chars().collect();
    let Some(end) = text.iter().position(|c| is_line_terminator(*c)) else {
        return false;
    };
    if end == 0 || text[end] != '\n' {
        return false;
    }
    let start = end + 1;
    let at = text[start..]
        .iter()
        .position(|c| !is_js_space(*c))
        .map_or(text.len(), |p| start + p);
    at > start && text[at..].starts_with(&['a', 't', ' ']) && position_on_line(&text[at + 3..])
}

/// JavaScript's line terminators (what `.` does not match).
fn is_line_terminator(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}')
}

/// JavaScript's `\s`.
fn is_js_space(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\u{b}' | '\u{c}' | '\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200a}'
                | '\u{2028}'
                | '\u{2029}'
                | '\u{202f}'
                | '\u{205f}'
                | '\u{3000}'
                | '\u{feff}'
    )
}

/// `.+:\d+:\d+` from the start of `text`, within its first line.
fn position_on_line(text: &[char]) -> bool {
    let end = text
        .iter()
        .position(|c| is_line_terminator(*c))
        .unwrap_or(text.len());
    let line = &text[..end];
    (1..line.len()).any(|p| {
        if line[p] != ':' {
            return false;
        }
        let digits = line[p + 1..]
            .iter()
            .take_while(|c| c.is_ascii_digit())
            .count();
        let after = p + 1 + digits;
        digits > 0
            && line.get(after) == Some(&':')
            && line.get(after + 1).is_some_and(char::is_ascii_digit)
    })
}

/// `stringifyMessage(message)` of a primitive value or a caught error: a string as it
/// is, anything else as `util.inspect` with the logger's options shows it (an error
/// without V8's stack frames).
fn stringify(message: &Value) -> String {
    match message {
        Value::String(text) => text.to_string_lossy(),
        other => js::inspect::inspect_logged(other).to_string_lossy(),
    }
}

/// `ConsoleLogger.lastTimestampAt`: when a `ConsoleLogger` last printed a line, in
/// milliseconds since the epoch (`NOT_YET`: never).
static LAST_LINE_AT: AtomicI64 = AtomicI64::new(NOT_YET);
const NOT_YET: i64 = i64::MIN;

/// `Date.now()`
fn now_ms() -> i64 {
    match SystemTime::now().duration_since(UNIX_EPOCH) {
        Ok(since) => i64::try_from(since.as_millis()).unwrap_or(i64::MAX),
        Err(before) => -i64::try_from(before.duration().as_millis()).unwrap_or(i64::MAX),
    }
}

/// A line was printed now (`ConsoleLogger.lastTimestampAt = Date.now()`).
fn mark_printed() {
    LAST_LINE_AT.store(now_ms(), Ordering::Relaxed);
}

/// `updateAndGetTimestampDiff()`: ` +<ms>ms` for a logger with `timestamp` once a line
/// has been printed, else nothing; either way this line is now the last one printed.
fn timestamp_diff(timestamp: bool) -> String {
    let now = now_ms();
    let last = LAST_LINE_AT.swap(now, Ordering::Relaxed);
    if timestamp && last != NOT_YET && last != 0 {
        format!(" +{}ms", i128::from(now) - i128::from(last))
    } else {
        String::new()
    }
}

/// Writes one line on stderr, ending with the time since the last line (`timestamp`)
/// and the current request's suffix.
fn write(level: Level, context: Option<&str>, message: &str, timestamp: bool) {
    let diff = timestamp_diff(timestamp);
    let mut out = line(level, context, message, &diff).into_bytes();
    out.push(b'\n');
    let _ = std::io::stderr().lock().write_all(&out);
}

fn line(level: Level, context: Option<&str>, message: &str, diff: &str) -> String {
    let suffix = current();
    let context = match context {
        Some(context) if !context.is_empty() => format!("[{context}] "),
        _ => String::new(),
    };
    format!(
        "nest-ultrafast: {} {context}{message}{diff}{}",
        level.as_str(),
        suffix.as_deref().map_or("", RequestLog::suffix)
    )
}

/// What a package adds to the lines Nest's logger writes while one request runs.
pub trait RequestLog: Send + Sync {
    /// The text appended to each line (`   Trace ID: <id>`).
    fn suffix(&self) -> &str;

    /// A route's handler took the request, and its reply has been made (after Nest's
    /// `ExceptionsHandler` logged an unknown error). `method` is the request's method,
    /// `path` the route's full path as mapped (`/items/:id`, global prefix included).
    fn routed(&self, _method: &str, _path: &str) {}
}

/// Gives each request its [`RequestLog`], when the request arrives.
pub trait RequestHook: Send + Sync {
    fn start(&self, request: &RequestHead) -> Arc<dyn RequestLog>;
}

static HOOK: Mutex<Option<Arc<dyn RequestHook>>> = Mutex::new(None);

thread_local! {
    /// The log of the request whose code this thread runs (with the realm held).
    static CURRENT: RefCell<Option<Arc<dyn RequestLog>>> = const { RefCell::new(None) };
}

/// Installs the hook every later request is given to (replacing an earlier one).
pub fn set_request_hook(hook: Arc<dyn RequestHook>) {
    *HOOK.lock().unwrap_or_else(PoisonError::into_inner) = Some(hook);
}

/// The [`RequestLog`] of a request that just arrived, if a hook is installed.
pub(crate) fn start_request(request: &RequestHead) -> Option<Arc<dyn RequestLog>> {
    let hook = HOOK.lock().unwrap_or_else(PoisonError::into_inner).clone();
    hook.map(|hook| hook.start(request))
}

/// The log of the request this thread is running, if any.
pub(crate) fn current() -> Option<Arc<dyn RequestLog>> {
    CURRENT.with(|current| current.borrow().clone())
}

/// Runs the code that follows as part of the request whose log is `log` (none: outside
/// any request), until the guard is dropped.
pub(crate) fn scope(log: Option<Arc<dyn RequestLog>>) -> Scope {
    let previous = CURRENT.with(|current| current.replace(log));
    Scope { previous }
}

/// Restores the log that was current before [`scope`].
pub(crate) struct Scope {
    previous: Option<Arc<dyn RequestLog>>,
}

impl Drop for Scope {
    fn drop(&mut self) {
        let previous = self.previous.take();
        CURRENT.with(|current| *current.borrow_mut() = previous);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Suffix(&'static str);

    impl RequestLog for Suffix {
        fn suffix(&self) -> &str {
            self.0
        }
    }

    #[test]
    fn lines_carry_the_suffix_of_the_current_request_only() {
        assert_eq!(
            line(Level::Error, Some("ExceptionsHandler"), "Error: x", ""),
            "nest-ultrafast: ERROR [ExceptionsHandler] Error: x"
        );
        {
            let _outer = scope(Some(Arc::new(Suffix("   Trace ID: a"))));
            assert_eq!(
                line(Level::Warn, Some("C"), "m", " +3ms"),
                "nest-ultrafast: WARN [C] m +3ms   Trace ID: a"
            );
            {
                let _inner = scope(None);
                assert_eq!(
                    line(Level::Log, Some("C"), "m", ""),
                    "nest-ultrafast: LOG [C] m"
                );
            }
            assert!(current().is_some());
        }
        assert!(current().is_none());
        assert_eq!(line(Level::Log, None, "m", ""), "nest-ultrafast: LOG m");
    }

    /// `isLogLevelEnabled`: listed levels, and those at least as high as the highest.
    #[test]
    fn levels_enable_what_they_list_and_what_is_higher() {
        let listed = [Level::Log, Level::Error, Level::Warn];
        assert!(enabled_in(Level::Log, &listed));
        assert!(enabled_in(Level::Fatal, &listed));
        assert!(!enabled_in(Level::Debug, &listed));
        assert!(enabled_in(Level::Error, &[Level::Log]));
        assert!(!enabled_in(Level::Verbose, &[Level::Log]));
        assert!(!enabled_in(Level::Fatal, &[]));
    }

    /// `getContextAndMessagesToPrint` and its stack variant, as `ConsoleLogger` reads
    /// what `Logger` passes it.
    #[test]
    fn arguments_are_read_as_console_logger_reads_them() {
        let s = Value::str;
        let own = || Some("Own".to_owned());
        let (messages, context) = context_and_messages(own(), vec![s("m"), s("Ctx")]);
        assert_eq!(messages.len(), 1);
        assert_eq!(context.as_deref(), Some("Ctx"));
        let (messages, context) = context_and_messages(own(), vec![s("m"), Value::Number(1.0)]);
        assert_eq!(messages.len(), 2);
        assert_eq!(context.as_deref(), Some("Own"));
        // `logger.error('m')` of `new Logger('Ctx')`: `['m', undefined, 'Ctx']`.
        let (messages, context, stack) =
            context_stack_and_messages(None, vec![s("m"), Value::Undefined, s("Ctx")]);
        assert_eq!(messages.len(), 1);
        assert_eq!(context.as_deref(), Some("Ctx"));
        assert!(matches!(stack, Some(Value::Undefined)));
        // `Logger.error('m', 'Ctx')`: two arguments, the second no stack.
        let (messages, context, stack) = context_stack_and_messages(None, vec![s("m"), s("Ctx")]);
        assert_eq!(messages.len(), 1);
        assert_eq!(context.as_deref(), Some("Ctx"));
        assert!(stack.is_none());
        // `logger.error('m', 'details')` of `new Logger('Ctx')`: `details` is the stack.
        let (messages, _, stack) =
            context_stack_and_messages(None, vec![s("m"), s("details"), s("Ctx")]);
        assert_eq!(messages.len(), 1);
        assert!(matches!(stack, Some(Value::String(_))));
    }

    /// `updateAndGetTimestampDiff`: no time before the first printed line, and only for
    /// a logger with `timestamp`; every line moves the last time on.
    #[test]
    fn timestamps_show_the_time_since_the_last_printed_line() {
        LAST_LINE_AT.store(NOT_YET, Ordering::Relaxed);
        assert_eq!(timestamp_diff(true), "");
        LAST_LINE_AT.store(now_ms() - 5, Ordering::Relaxed);
        assert_eq!(timestamp_diff(false), "");
        let diff = timestamp_diff(true);
        assert!(diff.starts_with(" +") && diff.ends_with("ms"), "{diff}");
        assert!(LAST_LINE_AT.load(Ordering::Relaxed) >= now_ms() - 1_000);
    }

    /// Below @nestjs/common 12.1.1 a `Logger` keeps the levels of its first call; the
    /// static target's own `ConsoleLogger` is made anew for each `new Logger()` set.
    #[test]
    fn old_loggers_keep_the_levels_of_their_first_call() {
        let mut state = State {
            target: Target::Default,
            levels: None,
            defaults: None,
            buffer: None,
            instances: Vec::new(),
            target_levels: None,
        };
        let boot = Some("Boot".to_owned());
        assert_eq!(made_with(&mut state, &boot, false, Snapshot::Own), LEVELS);
        apply(&mut state, Setting::Levels(vec![Level::Error]));
        assert_eq!(made_with(&mut state, &boot, false, Snapshot::Own), LEVELS);
        // Another context, or the `timestamp` option, is another `Logger`.
        assert_eq!(
            made_with(&mut state, &boot, true, Snapshot::Own),
            [Level::Error]
        );
        assert_eq!(
            made_with(&mut state, &None, false, Snapshot::Own),
            [Level::Error]
        );
        assert_eq!(
            made_with(&mut state, &boot, false, Snapshot::Target),
            [Level::Error]
        );
        apply(&mut state, Setting::Levels(vec![Level::Warn]));
        assert_eq!(
            made_with(&mut state, &boot, false, Snapshot::Target),
            [Level::Error]
        );
        apply(&mut state, Setting::Logger(None));
        assert_eq!(
            made_with(&mut state, &boot, false, Snapshot::Target),
            [Level::Warn]
        );
        assert_eq!(made_with(&mut state, &boot, false, Snapshot::Own), LEVELS);
    }

    /// `/^(.)+\n\s+at .+:\d+:\d+/` (@nestjs/common before 12.2.0), with Node's answers.
    #[test]
    fn old_stacks_are_recognized_as_nest_did() {
        let node = [
            ("Error: x\n    at f (/a.js:1:2)", true),
            ("x\n\tat a:1:2", true),
            ("Error: x\nat f (/a.js:1:2)", false),
            ("x\n    at :1:2", false),
            ("x\n    at f (/a.js:1)", false),
            ("\n    at f (/a.js:1:2)", false),
            ("Error: line one\nline two\n    at f (/a.js:1:2)", false),
            ("Error: a\n\n    at f (/a.js:1:2)", true),
            ("Error: a\r\n    at f (/a.js:1:2)", false),
            ("Error: a\n\u{a0}\u{3000}at f (/a.js:1:2)", true),
            ("Error: a\n \u{85}at f (/a.js:1:2)", false),
            (
                "Error: a\n    at JSON.parse (<anonymous>)\n    at f (/a.js:1:2)",
                false,
            ),
            ("Error: a\u{2028}\n    at f (/a.js:1:2)", false),
            (
                "Error: a\n    at f (/a.js:1:x)\n    at g (/b.js:1:2)",
                false,
            ),
            ("Error: a\n    at x:12:3)", true),
            ("Error: a\n    at :1:2:3", true),
            ("Error: a\n   \n  at f (/a.js:1:2)", true),
            ("Error: a\n  \u{feff}at f (/a.js:1:2)", true),
            ("Error: a\n  at f (/a.js:\u{661}:2)", false),
            ("a\nb\n    at f (/a.js:1:2)", false),
        ];
        for (text, matches) in node {
            assert_eq!(old_stack_regex(text), matches, "{text:?}");
        }
        assert!(!old_stack_format(&Value::Undefined).unwrap());
        assert!(!old_stack_format(&Value::Number(1.0)).unwrap());
        // `e.stack` of a caught error: its text, then V8's frames.
        let stack = |text: &str| {
            Value::from_object(js::Object::caught_stack(Arc::new(Thrown::exact_error(
                text,
            ))))
        };
        assert!(old_stack_format(&stack("Error: one line")).unwrap());
        assert!(!old_stack_format(&stack("Error: line one\nline two")).unwrap());
        assert!(old_stack_format(&stack("Error: ends with a newline\n")).unwrap());
        // A built-in's first frame (`at JSON.parse (<anonymous>)`) has no position: what
        // Nest read depends on it.
        assert!(old_stack_format(&stack("SyntaxError: Unexpected token")).is_err());
        assert!(!old_stack_format(&stack("SyntaxError: a\nb")).unwrap());
        // The application's own `new TypeError('x')`: its first frame is its code, with a
        // position, so Nest read it as a stack; the same text from a built-in is refused.
        let app_made = |class: &str, message: &str| {
            let thrown = Thrown::new_error(class, Some(&Value::str(message))).unwrap();
            Value::from_object(js::Object::caught_stack(Arc::new(thrown)))
        };
        assert!(old_stack_format(&app_made("TypeError", "one line")).unwrap());
        assert!(old_stack_format(&app_made("RangeError", "out")).unwrap());
        assert!(!old_stack_format(&app_made("TypeError", "a\nb")).unwrap());
        assert!(old_stack_format(&stack("TypeError: one line")).is_err());
        // Where Nest would print it as the context or a message, with V8's frames.
        let s = Value::str;
        assert!(old_stack_and_messages(None, vec![s("m"), stack("Error: a\nb")]).is_err());
        assert!(old_stack_and_messages(None, vec![stack("Error: a\nb")]).is_err());
        let (messages, _, read) =
            old_stack_and_messages(None, vec![s("m"), stack("Error: a")]).unwrap();
        assert_eq!(messages.len(), 1);
        assert!(read.is_some_and(|v| is_stack(&v)));
        let (_, context, read) =
            old_stack_and_messages(None, vec![s("m"), stack("Error: a\nb"), s("Ctx")]).unwrap();
        assert_eq!(context.as_deref(), Some("Ctx"));
        assert!(read.is_some_and(|v| is_stack(&v)));
    }

    /// `getContextAndStackAndMessagesToPrint` before @nestjs/common 12.2.0.
    #[test]
    fn old_error_arguments_are_read_as_nest_read_them() {
        let s = Value::str;
        let kind = |read: (Vec<Value>, Option<String>, Option<Value>)| {
            (read.0.len(), read.1, read.2.map(|v| stringify(&v)))
        };
        // One argument that looks like a stack: no message, the stack.
        let stack = "Error: x\n    at f (/a.js:1:2)";
        assert_eq!(
            kind(old_stack_and_messages(None, vec![s(stack)]).unwrap()),
            (0, None, Some(stack.to_owned()))
        );
        // `error(message, undefined)`: two messages (12.2.0 reads a stack).
        assert_eq!(
            kind(old_stack_and_messages(None, vec![s("m"), Value::Undefined]).unwrap()),
            (2, None, None)
        );
        assert_eq!(
            kind(context_stack_and_messages(
                None,
                vec![s("m"), Value::Undefined]
            )),
            (1, None, Some("undefined".to_owned()))
        );
        // A second string that is no stack is the context, as before.
        assert_eq!(
            kind(old_stack_and_messages(None, vec![s("m"), s("Ctx")]).unwrap()),
            (1, Some("Ctx".to_owned()), None)
        );
        // `logger.error('m')` of `new Logger('Ctx')`: as 12.2.0.
        assert_eq!(
            kind(old_stack_and_messages(None, vec![s("m"), Value::Undefined, s("Ctx")]).unwrap()),
            (1, Some("Ctx".to_owned()), Some("undefined".to_owned()))
        );
        // A stack whose message has two lines is no stack before 12.2.0: the context.
        let two = "Error: line one\nline two\n    at f (/a.js:1:2)";
        assert_eq!(
            kind(old_stack_and_messages(None, vec![s("static"), s(two)]).unwrap()),
            (1, Some(two.to_owned()), None)
        );
    }

    #[test]
    fn stacks_are_recognized_as_nest_does() {
        let s = Value::str;
        assert!(is_stack_format(&s("Error: x\n    at f (/a.js:1:2)")));
        assert!(is_stack_format(&s("x\n\tat a:1:2")));
        assert!(!is_stack_format(&s("Error: x\nat f (/a.js:1:2)")));
        assert!(!is_stack_format(&s("x\n    at :1:2")));
        assert!(!is_stack_format(&s("x\n    at f (/a.js:1)")));
        assert!(!is_stack_format(&Value::Undefined));
    }
}
