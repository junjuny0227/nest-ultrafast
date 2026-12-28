//! Bootstrap code run as application code: the entry file, `bootstrap()` and the
//! functions it calls are translated like any other code of the application, and
//! `NestFactory.create()` and the methods of the application it returns (`app`) are
//! operations of this module, in the order the code calls them.
//!
//! Nest's start has two fixed points, whatever code surrounds them:
//! `NestFactory.create(M, options)` scans the module graph and creates every instance,
//! and `app.listen()` runs `init()` (the lifecycle hooks; the `cors` option, the body
//! parsers, the modules' middleware and the router are mounted) and then
//! `server.listen()`. The backend gives both as a [`Plan`]: how to create the container
//! and how to build the routes once it is initialized, which only it can do (the
//! engine's VM or native code).
//!
//! What the binary fixes when it is built is checked here: the call sites of
//! `app.useGlobalPipes/Guards/Interceptors()`, `app.setGlobalPrefix()` and
//! `app.enableShutdownHooks()` shape the routes, so each must run exactly once, in
//! source order, before `app.listen()`; otherwise the start is refused.
//!
//! Nest runs `NestFactory.create()` and every method of the application inside its
//! `ExceptionsZone` ([`zoned`]): a throw there ends the process with status 1 after the
//! lines `bufferLogs` kept, so no `catch` and no `.catch()` handler of the application
//! runs, unless `abortOnError: false` makes the zone rethrow it.
//!
//! This module never ends the process itself: an end ([`exit`]) is a [`Thrown::Exit`]
//! that no application code catches, which the binary's entry point ([`finish`], or the
//! statement form's `main()`) turns into its exit status. Until then no more
//! application code runs: the microtask queue and the waits for I/O stop ([`exiting`]).

use std::{
    process::ExitCode,
    sync::{
        Mutex, MutexGuard, OnceLock, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
};

use crate::{
    App, Host, Port, Thrown, Value,
    body::{self, Kind},
    cors::Cors,
    di::{Container, CreateError, Injected},
    dispatch::Stage,
    gateway,
    js::{self, Object},
    log,
    middleware::{Error, Flow, HeaderChange, Middleware},
    packages::serve_static::{self, swagger},
    request::Request,
    settings::{self, Setting},
};

/// `NestFactory.create()` after the logger options: the container with every instance,
/// and what each `app.get(token)` returns (by the index the build gave it).
pub type Create = Box<dyn FnOnce() -> Result<(Container, Vec<Provided>), CreateError>>;

/// What one `app.get(token)` of the bootstrap's code returns ([`Plan::create`]).
#[derive(Clone)]
pub enum Provided {
    /// What the container holds for the token.
    Instance(Injected),
    /// No module provides the token, whose name this is: `app.get()` throws Nest's
    /// `UnknownElementException` when it runs (a standalone application context; for an
    /// HTTP application the build refuses the call).
    Missing(&'static str),
}
/// What `app.listen()` mounts once `init()` ran: the routes and the modules' layers.
pub type Routes = Box<dyn FnOnce(&Container) -> Result<App, String>>;
/// What `init()` registers before it: the gateways, in Nest's order, and how the installed
/// Nest runs them.
pub type Gateways =
    Box<dyn FnOnce(&Container) -> Result<(Vec<gateway::Gateway>, gateway::Releases), Thrown>>;

/// What the backend gives the bootstrap's code before it runs.
pub struct Plan {
    pub create: Create,
    pub routes: Routes,
    /// `None` for an application without gateways.
    pub gateways: Option<Gateways>,
    /// The `logger` option of `NestFactory.create()`.
    pub logger: Option<log::Setting>,
    /// `bufferLogs: true`.
    pub buffer_logs: bool,
    /// The call sites the build fixed, in source order: what each is and where.
    pub sites: Vec<(&'static str, &'static str)>,
    /// The signals of the `app.enableShutdownHooks()` sites, as Nest registers them.
    pub shutdown_signals: Option<Vec<&'static str>>,
    /// The status a `.catch()` handler of the bootstrap exits with.
    pub start_failure: Option<u8>,
    /// `rawBody: true` of `NestFactory.create()`: Nest's parsers keep `req.rawBody`.
    pub raw_body: bool,
    /// `bodyParser` of `NestFactory.create()` (`false`: `init()` mounts no parsers).
    pub body_parser: bool,
    /// The `app.useStaticAssets()` calls the build read, by [`Call::Static`]'s index.
    pub static_assets: Vec<serve_static::Options>,
    /// The installed `@nestjs/platform-express` is 12.7.0 or later: its
    /// `useStaticAssets()`, also Swagger's, passes a path that is not in plain form on
    /// ([`serve_static::is_plain_file_path`]).
    pub serve_files: bool,
    /// `SwaggerModule.createDocument()` and `setup()` as the build computed them.
    pub swagger: SwaggerPlan,
    /// `NestFactory.createApplicationContext()`: [`create`] also runs `init()`'s hooks,
    /// and the process ends once the entry's code settled and nothing is pending
    /// ([`finish`]).
    pub context: bool,
    /// `new FastifyAdapter()` given to `NestFactory.create()`.
    pub fastify: Option<crate::fastify::Options>,
}

/// The `SwaggerModule` calls of the bootstrap's code ([`Call::SwaggerDocument`],
/// [`Call::Swagger`]) and the files their static mounts serve.
#[derive(Debug, Default)]
pub struct SwaggerPlan {
    pub documents: Vec<swagger::Document>,
    pub setups: Vec<swagger::Setup>,
    pub assets: Option<std::sync::Arc<swagger::Assets>>,
}

struct State {
    logger: Option<log::Setting>,
    buffer_logs: bool,
    sites: Vec<(&'static str, &'static str)>,
    shutdown_signals: Option<Vec<&'static str>>,
    start_failure: Option<u8>,
    container: Option<Container>,
    providers: Vec<Provided>,
    /// A standalone application context ([`Plan::context`]).
    context: bool,
    /// `app.close()` of the context is running its hooks.
    closing: bool,
    /// The sites that ran, in order.
    ran: Vec<u32>,
    /// What the application mounted on Express, in call order (`app.enableCors()`,
    /// body parsers, static files).
    stages: Vec<Stage>,
    /// The `cors` option of `NestFactory.create()` (mounted by `init()`), as the `cors`
    /// middleware reads its options.
    cors_option: Option<Cors>,
    raw_body: bool,
    body_parser: bool,
    static_assets: Vec<serve_static::Options>,
    serve_files: bool,
    swagger: SwaggerPlan,
    /// The application runs on Fastify, also once `fastify` was taken by `app.listen()`.
    on_fastify: bool,
    /// [`Plan::fastify`], and what the bootstrap registered on it.
    fastify: Option<crate::fastify::Setup>,
    /// The options of the adapter of `app.useWebSocketAdapter()`, once it was called.
    websockets: Option<Value>,
    /// What `app.getUrl()` resolves to, once the server listens.
    url: Option<String>,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

type Hooks = (Option<Create>, Option<Routes>, Option<Gateways>);

thread_local! {
    /// The backend's [`Plan::create`], [`Plan::routes`] and [`Plan::gateways`]: code of the thread that runs
    /// the bootstrap (native closures are not `Send`).
    static HOOKS: std::cell::RefCell<Hooks> =
        const { std::cell::RefCell::new((None, None, None)) };
}

/// The backend's hook, taken: on the thread that started the bootstrap's code.
fn hook<T>(take: impl FnOnce(&mut Hooks) -> Option<T>, what: &str) -> Result<T, Thrown> {
    HOOKS.with(|hooks| take(&mut hooks.borrow_mut())).ok_or_else(|| {
        Thrown::unsupported(format!(
            "{what} running a second time, or after the bootstrap waited for I/O or a timer (on another thread of the binary then)"
        ))
    })
}

fn state() -> MutexGuard<'static, Option<State>> {
    STATE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Sets up what the bootstrap's code then does.
pub fn plan(plan: Plan) {
    HOOKS.with(|hooks| {
        *hooks.borrow_mut() = (Some(plan.create), Some(plan.routes), plan.gateways);
    });
    *state() = Some(State {
        logger: plan.logger,
        buffer_logs: plan.buffer_logs,
        sites: plan.sites,
        shutdown_signals: plan.shutdown_signals,
        start_failure: plan.start_failure,
        container: None,
        providers: Vec::new(),
        ran: Vec::new(),
        stages: Vec::new(),
        cors_option: None,
        raw_body: plan.raw_body,
        body_parser: plan.body_parser,
        static_assets: plan.static_assets,
        serve_files: plan.serve_files,
        swagger: plan.swagger,
        on_fastify: plan.fastify.is_some(),
        fastify: plan.fastify.map(crate::fastify::Setup::new),
        url: None,
        websockets: None,
        context: plan.context,
        closing: false,
    });
}

fn with<T>(f: impl FnOnce(&mut State) -> Result<T, Thrown>) -> Result<T, Thrown> {
    let mut guard = state();
    let state = guard.as_mut().ok_or_else(|| {
        Thrown::unsupported("bootstrap code without the backend's plan".to_owned())
    })?;
    f(state)
}

/// The value `NestFactory.create()` resolves to.
fn app_value() -> Value {
    Value::from_object(Object::app())
}

/// `abortOnError` of `NestFactory.create()`: Nest's default `true` until
/// [`abort_on_error`] says otherwise.
static ABORT_ON_ERROR: AtomicBool = AtomicBool::new(true);

/// `abortOnError` of `NestFactory.create()`, set before the bootstrap's code runs
/// (`false`: Nest's `ExceptionsZone` rethrows).
pub fn abort_on_error(abort: bool) {
    ABORT_ON_ERROR.store(abort, Ordering::Relaxed);
}

/// The status the process ends with, once something ended it ([`exit`]).
static EXIT: OnceLock<u8> = OnceLock::new();
/// Tells [`ended`] the status once [`exit`] recorded it.
static ENDED: OnceLock<tokio::sync::watch::Sender<Option<u8>>> = OnceLock::new();

fn ended_sender() -> &'static tokio::sync::watch::Sender<Option<u8>> {
    ENDED.get_or_init(|| tokio::sync::watch::channel(None).0)
}

/// `process.exit(status)` while application code runs: from here on no more of it runs
/// ([`exiting`]), and the returned [`Thrown::Exit`] goes up to the binary's entry point,
/// past every `catch` and `finally`, which exits with `status` ([`finish`]). Code that
/// runs on its own (a timer callback that threw, [`crate::js::timers`]) ends a serving
/// process through [`ended`].
pub fn exit(status: u8) -> Thrown {
    let status = *EXIT.get_or_init(|| status);
    ended_sender().send_replace(Some(status));
    Thrown::Exit(status)
}

/// Resolves with the status once [`exit`] said the process ends: the server stops
/// serving then ([`crate::server`]).
pub async fn ended() -> u8 {
    let mut receiver = ended_sender().subscribe();
    loop {
        if let Some(status) = *receiver.borrow_and_update() {
            return status;
        }
        if receiver.changed().await.is_err() {
            std::future::pending::<()>().await;
        }
    }
}

/// The status of the process's end, once [`exit`] said it ends: the microtask queue and
/// the waits for I/O stop, as Node runs no JavaScript after `process.exit()`.
pub fn exiting() -> Option<u8> {
    EXIT.get().copied()
}

/// What Nest's `ExceptionsZone` did with an error ([`exceptions_zone`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[must_use]
pub enum Zone {
    /// Its teardown, `process.exit(1)`: the process ends with status 1.
    Ended,
    /// `abortOnError: false`: back to the caller, which rethrows.
    Rethrown,
}

/// Nest's `ExceptionsZone` once `NestFactory.create()` or a synchronous method of the
/// application threw (`errors/exceptions-zone.js`): `ExceptionHandler` logs the error
/// (the binary writes `line`, its own line about it; `None` when the error is rethrown
/// and reported where it ends), `Logger.flush()` writes the lines `bufferLogs` kept
/// (`autoFlushLogs` is on), then the teardown: `process.exit(1)` ([`Zone::Ended`]), so
/// that no `catch` and no `.catch()` handler of the application runs; or, under
/// `abortOnError: false`, back to the caller, which rethrows. A throw of the
/// application's logger during the flush leaves the zone before its teardown, as in
/// Nest: it is returned.
fn exceptions_zone(line: Option<&str>) -> Result<Zone, Thrown> {
    if let Some(line) = line {
        log::exception_handler(line);
    }
    log::flush()?;
    Ok(if ABORT_ON_ERROR.load(Ordering::Relaxed) {
        Zone::Ended
    } else {
        Zone::Rethrown
    })
}

/// A synchronous method of the application (Nest's exception proxy runs it in
/// [`exceptions_zone`]): an error ends the process with status 1 ([`exit`]), or is
/// rethrown.
pub fn zoned<T>(outcome: Result<T, Thrown>) -> Result<T, Thrown> {
    let Err(thrown) = outcome else {
        return outcome;
    };
    // The end of the process passes every zone untouched.
    if let Thrown::Exit(_) = thrown {
        return Err(thrown);
    }
    let line = ABORT_ON_ERROR
        .load(Ordering::Relaxed)
        .then(|| format!("bootstrap() threw {}", thrown.report()));
    match exceptions_zone(line.as_deref())? {
        Zone::Ended => Err(exit(1)),
        Zone::Rethrown => Err(thrown),
    }
}

/// [`zoned`] for a method of Nest's application (`zone`), not for one of the Express
/// instance or for what the code computes before calling it.
fn zoned_if<T>(zone: bool, outcome: Result<T, Thrown>) -> Result<T, Thrown> {
    if zone { zoned(outcome) } else { outcome }
}

/// `NestFactory.create()` of the statement form failed with `message`
/// ([`exceptions_zone`]), called by the binary's `main()` before any application code of
/// the bootstrap runs: [`Zone::Ended`], `main()` exits with status 1 without another
/// line; or, under `abortOnError: false`, [`Zone::Rethrown`]: the caller goes on to the
/// failed start (the line, the `.catch()` handler).
pub fn create_failed(message: &str) -> Zone {
    let line = ABORT_ON_ERROR.load(Ordering::Relaxed).then_some(message);
    match exceptions_zone(line) {
        Ok(zone) => zone,
        Err(thrown) => {
            // Only the application's own logger throws, and the statement form sets none
            // before `NestFactory.create()`.
            eprintln!(
                "nest-ultrafast: the application's logger threw {} while Nest flushed the lines `bufferLogs` kept",
                thrown.report()
            );
            Zone::Rethrown
        }
    }
}

/// A start that cannot go on: the line, the `.catch()` handler's lines, then the status
/// the process ends with: Node's for an unhandled rejection, or the handler's.
fn failed(message: &str) -> u8 {
    let status = state().as_ref().and_then(|s| s.start_failure);
    eprintln!("nest-ultrafast: {message}");
    crate::app::run_failure_handler();
    status.unwrap_or(1)
}

/// `NestFactory.create(M, options)`: the logger options, then every instance. `cors`
/// is the `cors` option when the application computes it at startup.
pub fn create(cors: Option<Value>) -> Result<Value, Thrown> {
    let make = hook(|hooks| hooks.0.take(), "`NestFactory.create()`")?;
    let (logger, buffer_logs) = with(|state| Ok((state.logger.take(), state.buffer_logs)))?;
    // `applyOptions()`: nothing for a falsy `cors`, `enableCors()` for another value
    // that is no object or function, `enableCors(cors)` for one.
    let cors = match cors {
        Some(value) if !value.truthy() => None,
        Some(Value::Object(object)) => crate::cors::from_options(&Value::Object(object))?,
        Some(_) => Some(Cors::new(Some(crate::cors::Origin::Any))),
        None => None,
    };
    let context = with(|state| Ok(state.context))?;
    if context {
        // `createApplicationContext()` calls `context.flushLogsOnOverride()` (its
        // `autoFlushLogs` is `true`): `app.useLogger()` then flushes what was buffered.
        log::flush_logs_on_override();
    }
    log::start(logger, buffer_logs)?;
    // The instances' constructors run translated code: the realm stays held.
    let (container, providers) = match make() {
        Ok(created) => created,
        // `ExceptionsZone.asyncRun()` around the scan and the instances: the process ends,
        // or `create()` rejects with the error (`abortOnError: false`).
        Err(error) => {
            return Err(match exceptions_zone(Some(&error.message))? {
                Zone::Ended => exit(1),
                Zone::Rethrown => error
                    .thrown
                    .map_or_else(|| Thrown::error(error.message), |thrown| *thrown),
            });
        }
    };
    // `createApplicationContext()` returns `context.init()`: the lifecycle hooks run now.
    // `init()` is async, so a hook's throw is a rejection (no `ExceptionsZone`).
    if context && let Err(failed) = container.initialize_context() {
        return Err(match failed {
            crate::di::InitError::Hook(message) => Thrown::error(message),
            crate::di::InitError::Logger(thrown) => thrown,
        });
    }
    with(|state| {
        state.container = Some(container);
        state.providers = shared(providers);
        state.cors_option = cors;
        Ok(())
    })?;
    Ok(app_value())
}

/// Whether `receiver` is a context `app.select()` returned, whose methods Nest runs
/// without its `ExceptionsZone`.
fn selected(receiver: &Value) -> bool {
    matches!(receiver, Value::Object(object) if object.borrow().is_selected_context())
}

/// `select(module)` of a standalone application context: the selected context, or
/// Nest's `UnknownModuleException` for the module class `missing`.
pub fn select(missing: Option<&str>) -> Result<Value, Thrown> {
    match missing {
        None => Ok(Value::from_object(Object::selected_context())),
        Some(name) => Err(Thrown::exact_error(format!(
            "Error: Nest could not select the given module (\"{name}\" does not exist in current context)."
        ))),
    }
}

/// `await app.close()` of a standalone application context: `onModuleDestroy()`,
/// `beforeApplicationShutdown()`, then `onApplicationShutdown()`, without a signal, in
/// Nest's order (a hook's throw is logged and the shutdown goes on), then the promise
/// of `undefined`. The hooks run when it is called: the build lets code only await or
/// return it, where Node's few microtask hops before the first hook are not observable
/// (docs/diagnostics.md#known-differences).
pub fn close() -> Result<Value, Thrown> {
    let container = with(|state| {
        if !state.context {
            return Err(Thrown::unsupported(
                "`app.close()` of Nest's HTTP application".to_owned(),
            ));
        }
        if state.closing {
            return Err(Thrown::unsupported(
                "`app.close()` while the context is closing (Nest before 12.0.2 runs the shutdown again, later releases wait for the running one)"
                    .to_owned(),
            ));
        }
        state.closing = true;
        state.container.take().ok_or_else(|| {
            Thrown::unsupported(
                "`app.close()` before `NestFactory.createApplicationContext()`".to_owned(),
            )
        })
    })?;
    // The hooks run translated code, which may call `app.get()`: the state is not held.
    for phase in [
        crate::di::ShutdownPhase::Destroy,
        crate::di::ShutdownPhase::BeforeShutdown,
        crate::di::ShutdownPhase::Shutdown,
    ] {
        container.shutdown_hooks(phase, None);
    }
    with(|state| {
        state.container = Some(container);
        state.closing = false;
        Ok(())
    })?;
    if let Some(status) = exiting() {
        return Err(Thrown::Exit(status));
    }
    Ok(Value::Promise(js::promise::Promise::settled(Ok(
        Value::Undefined,
    ))))
}

/// `await app.init()` of a standalone application context, which
/// `createApplicationContext()` initialized: Nest returns the context again.
pub fn init(receiver: Value) -> Result<Value, Thrown> {
    Ok(Value::Promise(js::promise::Promise::settled(Ok(receiver))))
}

/// One object per instance, whichever tokens and calls get it: `===` compares objects.
fn shared(providers: Vec<Provided>) -> Vec<Provided> {
    let mut made: Vec<(crate::di::Instance, Value)> = Vec::new();
    providers
        .into_iter()
        .map(|provided| {
            let Provided::Instance(Injected::Object { instance, dispatch }) = provided else {
                return provided;
            };
            if let Some((_, value)) = made
                .iter()
                .find(|(of, _)| std::sync::Arc::ptr_eq(of, &instance))
            {
                return Provided::Instance(Injected::Value(value.clone()));
            }
            let value = Value::from_object(Object::injected(Injected::Object {
                instance: std::sync::Arc::clone(&instance),
                dispatch,
            }));
            made.push((instance, value.clone()));
            Provided::Instance(Injected::Value(value))
        })
        .collect()
}

/// `app.get(token)`: the provider the build resolved the token to.
pub fn get(index: u32) -> Result<Value, Thrown> {
    with(|state| {
        let provided = state
            .providers
            .get(index as usize)
            .cloned()
            .ok_or_else(|| {
                Thrown::unsupported("`app.get()` before `NestFactory.create()`".to_owned())
            })?;
        Ok(match provided {
            Provided::Instance(Injected::Value(value)) => value,
            Provided::Instance(object) => Value::from_object(Object::injected(object)),
            Provided::Missing(name) => {
                return Err(Thrown::exact_error(format!(
                    "Error: Nest could not find {name} element (this provider does not exist in the current context)"
                )));
            }
        })
    })
}

/// `await app.resolve(Token)` of a provider whose dependency tree is static and that is
/// no transient: `resolvePerContext()` returns `this.get(...)`, and the async
/// `resolve()` returns that promise, which its own adopts two jobs later.
pub fn resolve(index: u32) -> Result<Value, Thrown> {
    let provider = get(index)?;
    let inner = js::promise::Promise::settled(Ok(provider));
    let outer = js::promise::Promise::pending();
    js::promise::resolve(&outer, Value::Promise(inner));
    Ok(Value::Promise(outer))
}

/// A call whose effect the build fixed (site `index`): it must run before `app.listen()`.
pub fn site(index: u32) -> Result<Value, Thrown> {
    with(|state| {
        let (what, at) = state.sites[index as usize];
        if state.url.is_some() {
            return Err(Thrown::unsupported(format!(
                "`{what}` ({at}) after `app.listen()`, when the routes are fixed"
            )));
        }
        state.ran.push(index);
        Ok(Value::Undefined)
    })
}

/// `app.enableCors(options)`: Nest mounts the `cors` middleware at once.
pub fn enable_cors(options: Option<Value>) -> Result<Value, Thrown> {
    let cors = match options {
        Some(value) => crate::cors::from_options(&value)?,
        None => Some(Cors::new(Some(crate::cors::Origin::Any))),
    };
    with(|state| {
        if state.url.is_some() {
            return Err(Thrown::unsupported(
                "`app.enableCors()` after `app.listen()` (Express mounts it after the router then)"
                    .to_owned(),
            ));
        }
        // A falsy `origin`: the middleware lets every request through unchanged.
        state
            .stages
            .push(Stage::Cors(cors.unwrap_or_else(|| Cors::new(None))));
        Ok(Value::Undefined)
    })
}

/// A layer the application mounts on Express: it runs before the router only when
/// mounted before `app.listen()`.
fn mount(what: &str, stage: Stage) -> Result<Value, Thrown> {
    with(|state| {
        if state.url.is_some() {
            return Err(Thrown::unsupported(format!(
                "{what} after `app.listen()` (Express mounts it after the router then)"
            )));
        }
        state.stages.push(stage);
        // Nest's `use*()` methods return the application.
        Ok(app_value())
    })
}

/// `app.set(setting, value)` (`enable`/`disable`: `true`/`false`), also on the Express
/// instance.
pub fn set(setting: Setting, value: &Value) -> Result<Value, Thrown> {
    settings::set(setting, value)?;
    // Express returns its application: the same value here.
    Ok(app_value())
}

/// `app.useBodyParser(kind, options)` (`nest`: with Nest's `rawBody` option) or
/// `app.use([mounts, ]express[kind](options))` (`express`: on the Express instance).
/// Nest's `ExceptionsZone` runs `app.useBodyParser()` and `app.use()`, but not
/// `express[kind](options)`, which the code calls before `app.use()`.
pub fn body_parser(
    kind: Kind,
    nest: bool,
    express: bool,
    mounts: Option<Value>,
    options: Option<Value>,
) -> Result<Value, Thrown> {
    let raw_body = nest && with(|state| Ok(state.raw_body))?;
    let parser = zoned_if(
        nest,
        body::Parser::with_options(kind, &options.unwrap_or(Value::Undefined), raw_body),
    )?;
    let what = if nest {
        "`app.useBodyParser()`".to_owned()
    } else {
        format!("`app.use({}())`", kind.function_name())
    };
    zoned_if(
        !express,
        mounts
            .map(|value| mount_paths(&value))
            .transpose()
            .and_then(|mounts| mount(&what, Stage::Parser { parser, mounts })),
    )
}

/// The path (or paths) of `app.use(path, fn)`: plain paths only (no path-to-regexp
/// syntax), which match as Express matches them.
fn mount_paths(value: &Value) -> Result<Vec<String>, Thrown> {
    let paths = match value {
        Value::String(path) => vec![path.to_string_lossy()],
        Value::Array(items) => {
            let mut paths = Vec::new();
            for item in items.borrow().iter() {
                match item {
                    Value::String(path) => paths.push(path.to_string_lossy()),
                    _ => {
                        return Err(Thrown::unsupported(
                            "a path of `app.use()` that is no string".to_owned(),
                        ));
                    }
                }
            }
            paths
        }
        _ => {
            return Err(Thrown::unsupported(
                "a path of `app.use()` that is no string".to_owned(),
            ));
        }
    };
    for path in &paths {
        let plain = path.starts_with('/')
            && path
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"/._~-".contains(&b));
        if !plain {
            return Err(Thrown::unsupported(format!(
                "the path `{path}` of `app.use()`: only plain paths (no path-to-regexp syntax) are reproduced"
            )));
        }
    }
    Ok(paths)
}

/// `app.use([path, ]middleware)` of a function of the application, helmet or
/// cookie-parser.
fn use_middleware(
    what: &str,
    mounts: Option<Value>,
    middleware: Middleware,
) -> Result<Value, Thrown> {
    let mounts = match mounts {
        None => None,
        Some(value) => Some(mount_paths(&value)?),
    };
    mount(what, Stage::Use { middleware, mounts })
}

/// What the `next` of the middleware running on this thread was called with.
enum Next {
    Waiting,
    Called(Option<Error>),
}

thread_local! {
    static NEXT: std::cell::RefCell<Option<Next>> = const { std::cell::RefCell::new(None) };
}

/// `next()` or `next(err)` of the application's middleware (`err` a caught error).
pub fn next(error: Option<Value>) -> Result<Value, Thrown> {
    let error = match error {
        None => None,
        Some(value) => Some(Error::Thrown(
            crate::exception::caught_error(&value)
                .map(|thrown| (*thrown).clone())
                .ok_or_else(|| {
                    Thrown::unsupported("`next()` with a value that is no error".to_owned())
                })?,
        )),
    };
    NEXT.with(|slot| match slot.borrow_mut().as_mut() {
        Some(state @ Next::Waiting) => {
            *state = Next::Called(error);
            Ok(Value::Undefined)
        }
        Some(Next::Called(_)) => Err(Thrown::unsupported(
            "`next()` called twice by one middleware".to_owned(),
        )),
        None => Err(Thrown::unsupported(
            "`next()` of a middleware after it returned (after waiting for I/O or a timer)"
                .to_owned(),
        )),
    })
}

/// The part of `url` after a mount path Express strips for the middleware (router 2's
/// `trimPrefix`), with a leading `/`.
fn strip_mount(mounts: &[String], url: &str) -> Option<String> {
    let path_end = url.find('?').unwrap_or(url.len());
    mounts.iter().find_map(|mount| {
        let mount = mount.trim_end_matches('/');
        if mount.is_empty() {
            return None;
        }
        let head = url.get(..mount.len())?;
        let rest = &url[mount.len()..];
        let boundary = mount.len() == path_end || rest.starts_with('/') || rest.starts_with('?');
        (head.eq_ignore_ascii_case(mount) && boundary && mount.len() <= path_end).then(|| {
            if rest.starts_with('/') {
                rest.to_owned()
            } else {
                format!("/{rest}")
            }
        })
    })
}

/// Runs a middleware function of the application (router 2's `Layer.handleRequest` /
/// `handleError`): with `req` (its `url` relative to the mount), `res` and `next`
/// (`err` first for error middleware). A throw, or a rejection of the promise it
/// returns, is `next(err)`. The function must call `next()` or send the response before
/// its promise settles: waiting for I/O or a timer first is not reproduced.
pub(crate) fn run_middleware(
    express: &std::sync::Arc<Request>,
    function: &js::function::Function,
    params: u32,
    mounts: Option<&[String]>,
    error: Option<Error>,
) -> Flow {
    let unsupported = |what: &str| Flow::Error(Error::Thrown(Thrown::unsupported(what.to_owned())));
    let _realm = crate::realm::enter();
    let req = express.js_object();
    let mut args = Vec::new();
    if params == 4 {
        match error {
            Some(Error::Thrown(thrown)) => args.push(crate::exception::caught(thrown)),
            _ => {
                return unsupported(
                    "an error middleware of the application receiving an error of Express or a body parser (its properties are not modeled)",
                );
            }
        }
    }
    args.push(req.clone());
    args.push(crate::response::object(std::sync::Arc::clone(express)));
    args.push(Value::Undefined);
    let original = express.head().original_url.clone();
    let stripped = mounts.and_then(|mounts| strip_mount(mounts, &original));
    if let Some(url) = &stripped
        && let Err(thrown) = js::set(&req, "url", Value::str(url))
    {
        return Flow::Error(Error::Thrown(thrown));
    }
    let previous = NEXT.with(|slot| slot.borrow_mut().replace(Next::Waiting));
    let outcome = function.call(args);
    js::run_microtasks();
    let called = NEXT.with(|slot| std::mem::replace(&mut *slot.borrow_mut(), previous));
    if stripped.is_some()
        && let Err(thrown) = js::set(&req, "url", Value::str(&original))
    {
        return Flow::Error(Error::Thrown(thrown));
    }
    let ended = express.ended();
    // A throw, or a rejection, is `next(err)`.
    let thrown = match outcome {
        Err(thrown) => Some(thrown),
        Ok(Value::Promise(promise)) => match promise.result() {
            Some(Err(thrown)) => Some(thrown),
            Some(Ok(_)) => None,
            None if ended.is_none() && matches!(called, Some(Next::Waiting) | None) => {
                return unsupported(
                    "a middleware that waits for I/O or a timer before it calls `next()` or sends the response",
                );
            }
            None => None,
        },
        Ok(_) => None,
    };
    match (ended, called, thrown) {
        (Some(_), Some(Next::Called(_)), _) | (Some(_), _, Some(_)) => unsupported(
            "a middleware that goes on (`next()`, or a throw) after it sent the response (Nest's handlers then write to a sent response)",
        ),
        (Some(outgoing), _, None) => Flow::Done(outgoing),
        (None, Some(Next::Called(_)), Some(_)) => {
            unsupported("a middleware that throws after it called `next()`")
        }
        (None, _, Some(thrown)) => Flow::Error(Error::Thrown(thrown)),
        (None, Some(Next::Called(None)), None) => Flow::Next,
        (None, Some(Next::Called(Some(error))), None) => Flow::Error(error),
        (None, _, None) => unsupported(
            "a middleware that neither calls `next()` nor sends a response (Node would leave the request open)",
        ),
    }
}

/// What the bootstrap registers on the Fastify instance (`what`), before it listens.
fn on_fastify(
    what: &str,
    register: impl FnOnce(&mut crate::fastify::Setup) -> Result<(), Thrown>,
) -> Result<Value, Thrown> {
    with(|state| match &mut state.fastify {
        Some(setup) => {
            register(setup)?;
            Ok(app_value())
        }
        None => Err(Thrown::unsupported(format!(
            "{what} after `app.listen()` (Fastify registers no plugin then)"
        ))),
    })
}

/// `app.useStaticAssets(path, options)` (the build read it: `index`), or
/// `app.useStaticAssets({ root, prefix })` on Fastify.
pub fn static_assets(index: u32) -> Result<Value, Thrown> {
    if with(|state| Ok(state.on_fastify))? {
        let options = with(|state| Ok(state.static_assets[index as usize].clone()))?;
        return on_fastify("`app.useStaticAssets()`", |setup| setup.mount(&options));
    }
    let (options, serve_files) = with(|state| {
        Ok((
            state.static_assets[index as usize].clone(),
            state.serve_files,
        ))
    })?;
    mount(
        "`app.useStaticAssets()`",
        Stage::Layer(serve_static::express_static(&options, serve_files)),
    )
}

/// The `app.setGlobalPrefix()` sites `what` (at `at`) was computed after, when one has
/// not run yet: the build computed what it serves with the prefix.
fn prefix_ran(state: &State, sites: &[u32], what: &str, at: &str) -> Result<(), Thrown> {
    match sites.iter().find(|site| !state.ran.contains(site)) {
        None => Ok(()),
        Some(&site) => Err(Thrown::unsupported(format!(
            "`{what}` ({at}) before `app.setGlobalPrefix()` ({}) ran: the build computed what it serves under that prefix",
            state.sites[site as usize].1
        ))),
    }
}

/// `SwaggerModule.createDocument(app, config, options)`: the build computed the
/// document; the code only passes it on to `SwaggerModule.setup()`.
pub fn swagger_document(index: u32) -> Result<Value, Thrown> {
    with(|state| {
        let document = &state.swagger.documents[index as usize];
        prefix_ran(
            state,
            &document.prefix_sites,
            "SwaggerModule.createDocument()",
            &document.at,
        )?;
        Ok(Value::Undefined)
    })
}

/// `SwaggerModule.setup(path, app, document, options)`: what it registers on Express,
/// in its order.
pub fn swagger_setup(index: u32) -> Result<Value, Thrown> {
    let (layers, at) = with(|state| {
        let setup = &state.swagger.setups[index as usize];
        prefix_ran(
            state,
            &setup.prefix_sites,
            "SwaggerModule.setup()",
            &setup.at,
        )?;
        let layers = swagger::layers(setup, state.swagger.assets.as_ref(), state.serve_files)
            .map_err(Thrown::unsupported)?;
        Ok((layers, setup.at.clone()))
    })?;
    // The build refuses a call it sees after `app.listen()`; this is one it did not see.
    let what = format!("`SwaggerModule.setup()` ({at})");
    for layer in layers {
        mount(&what, Stage::Layer(layer))?;
    }
    Ok(Value::Undefined)
}

/// Whether the sites that ran are the build's, each once, in order; else the refusal.
fn check_sites(state: &State) -> Result<(), String> {
    for (position, &(what, at)) in state.sites.iter().enumerate() {
        match state.ran.get(position) {
            Some(&ran) if ran as usize == position => {}
            Some(&ran) if (ran as usize) < position => {
                let (what, at) = state.sites[ran as usize];
                return Err(format!(
                    "`{what}` ({at}) running twice: what it does is fixed when the application is built"
                ));
            }
            _ => {
                return Err(format!(
                    "`{what}` ({at}) not running exactly once, in source order, before `app.listen()`: what it does (the routes, their enhancers, the prefix) is fixed when the application is built"
                ));
            }
        }
    }
    if let Some(&extra) = state.ran.get(state.sites.len()) {
        let (what, at) = state.sites[extra as usize];
        return Err(format!(
            "`{what}` ({at}) running twice: what it does is fixed when the application is built"
        ));
    }
    Ok(())
}

/// `await app.listen(port, host, callback)`: `init()`, then the server listens, then
/// the callback runs (Node calls it on `'listening'`, after the promise resolved), then
/// the promise's continuation. Resolves to `undefined` (the build refuses code that
/// uses what it resolves to).
pub fn listen(
    port: Value,
    host: Option<Value>,
    callback: Option<js::function::Function>,
) -> Result<Value, Thrown> {
    let (container, stages, signals, fastify) = with(|state| {
        if state.url.is_some() {
            return Err(Thrown::unsupported("a second `app.listen()`".to_owned()));
        }
        let container = state.container.take().ok_or_else(|| {
            Thrown::unsupported("`app.listen()` before `NestFactory.create()`".to_owned())
        })?;
        check_sites(state).map_err(Thrown::unsupported)?;
        let mut stages: Vec<Stage> = std::mem::take(&mut state.stages);
        // `init()`: `applyOptions()` (the `cors` option), then, unless `bodyParser:
        // false`, `registerParserMiddleware()`: Nest's JSON and urlencoded parsers, each
        // unless a parser of that name (`jsonParser`, `urlencodedParser`) is mounted.
        stages.extend(state.cors_option.take().map(Stage::Cors));
        // Fastify parses bodies itself.
        if state.body_parser && state.fastify.is_none() {
            for kind in [Kind::Json, Kind::Urlencoded] {
                let applied = stages.iter().any(
                    |stage| matches!(stage, Stage::Parser { parser, .. } if parser.kind == kind),
                );
                if !applied {
                    stages.push(Stage::Parser {
                        parser: body::Parser::new(kind, state.raw_body),
                        mounts: None,
                    });
                }
            }
        }
        Ok((
            container,
            stages,
            state.shutdown_signals.take(),
            state.fastify.take(),
        ))
    })?;
    let routes = hook(|hooks| hooks.1.take(), "`app.listen()`")?;
    let cors = stages
        .iter()
        .filter(|stage| matches!(stage, Stage::Cors(_)))
        .count();
    if cors > 1 {
        return Err(Thrown::unsupported(
            "CORS enabled twice (`app.enableCors()` or the `cors` option of `NestFactory.create()`)".to_owned(),
        ));
    }
    let websockets = websockets(&container)?;
    // `init()`: a hook or the application's logger that throws rejects `listen()`.
    let ready = websockets.as_ref().map(|_| gateway::accept_clients as fn());
    match container.initialize(ready) {
        Ok(()) => {}
        Err(crate::di::InitError::Hook(message)) => return Err(Thrown::error(message)),
        Err(crate::di::InitError::Logger(thrown)) => return Err(thrown),
    }
    let on_fastify = fastify.is_some();
    let mut app = routes(&container)
        .map_err(Thrown::unsupported)?
        .stages(stages)
        .fastify(fastify)
        .gateways(websockets);
    // As the statement form: the line, then the start fails.
    let port = if on_fastify {
        crate::fastify::listen::port(&port)
    } else {
        Port::value(port).resolve()
    };
    let port = match port {
        Ok(port) => port,
        Err(message) => return Err(exit(failed(&message))),
    };
    let host = match host {
        Some(Value::Undefined) | None => None,
        Some(value) => Host::value(value).resolve(),
    };
    // A timer callback's uncaught exception ended the process while it started.
    if let Some(status) = exiting() {
        return Err(Thrown::Exit(status));
    }
    app = match signals {
        Some(signals) => app.enable_shutdown_hooks(container, &signals),
        None => {
            Box::leak(Box::new(container));
            app
        }
    };
    let url = match crate::server::start(app, port, host) {
        Ok(url) => url,
        Err(error) => {
            eprintln!("nest-ultrafast: {error}");
            return Err(Thrown::error(error.to_string()));
        }
    };
    with(|state| {
        state.url = Some(url);
        Ok(())
    })?;
    // Before @nestjs/core 12.1.1, the server's `listen()` callback flushes the lines
    // `bufferLogs` kept, before it resolves: a throw there is an uncaught exception.
    if !crate::releases::get().listen_flush
        && let Err(thrown) = log::flush()
    {
        if let Thrown::Exit(_) = thrown {
            return Err(thrown);
        }
        eprintln!("nest-ultrafast: {}", listen_flush_threw(&thrown));
        return Err(exit(1));
    }
    if let Some(callback) = callback {
        // Called from the server's `'listening'` event: a throw is an uncaught
        // exception, which ends the process whatever handles the bootstrap's promise.
        if let Err(thrown) = callback.call(Vec::new()) {
            if let Thrown::Exit(_) = thrown {
                return Err(thrown);
            }
            eprintln!(
                "nest-ultrafast: the callback of app.listen() threw {}",
                thrown.report()
            );
            return Err(exit(1));
        }
        js::run_microtasks();
    }
    Ok(Value::Undefined)
}

/// `registerWsModule()` of `init()`: the gateways get their servers, and the ports of their
/// own open, before any lifecycle hook runs. Clients are turned away until those are done.
fn websockets(container: &Container) -> Result<Option<crate::server::WebSockets>, Thrown> {
    let Some(gateways) = HOOKS.with(|hooks| hooks.borrow_mut().2.take()) else {
        return Ok(None);
    };
    let adapter = with(|state| Ok(state.websockets.take()))?;
    let (gateways, releases) = gateways(container)?;
    let adapter = match adapter {
        Some(options) => options,
        // `initializeAdapter()` makes a `new IoAdapter(httpServer)`.
        None if releases.socket_io.is_some() => Value::Undefined,
        None => {
            return Err(Thrown::unsupported(
                "a gateway whose `app.useWebSocketAdapter(new WsAdapter(app))` did not run before `app.listen()` (Nest takes Socket.IO then)"
                    .to_owned(),
            ));
        }
    };
    let setup = gateway::register(gateways, &adapter, releases)?;
    // `init()` goes on in the same turn: a rejection of `afterInit()` is reported once the
    // first hooks were called.
    js::promise::run_jobs();
    crate::server::open(setup)
        .map(Some)
        .map_err(|error| Thrown::error(error.to_string()))
}

/// `app.useWebSocketAdapter(new WsAdapter(app, options))`, or `IoAdapter`
fn web_socket_adapter(options: Value) -> Result<Value, Thrown> {
    with(|state| {
        if state.url.is_some() {
            return Err(Thrown::unsupported(
                "`app.useWebSocketAdapter()` after `app.listen()`, when the gateways have theirs"
                    .to_owned(),
            ));
        }
        state.websockets = Some(options);
        Ok(app_value())
    })
}

/// The binary's line for an application logger that threw while the server's
/// `listen()` callback flushed the buffered lines (Nest below @nestjs/core 12.1.1): Node
/// reports the uncaught exception and exits with status 1.
pub fn listen_flush_threw(thrown: &Thrown) -> String {
    format!(
        "the application's logger threw {} while Nest flushed the lines `bufferLogs` kept in the server's `listen()` callback: an uncaught exception",
        thrown.report()
    )
}

/// `await app.getUrl()`.
pub fn url() -> Result<Value, Thrown> {
    with(|state| {
        state
            .url
            .as_deref()
            .map(Value::str)
            .ok_or_else(|| Thrown::unsupported("`app.getUrl()` before `app.listen()`".to_owned()))
    })
}

/// The bootstrap's code has settled with `outcome` (the binary's entry point): an end of
/// the process ([`exit`]) is its status; a rejection fails the start; else the process
/// serves until it is stopped (or ends, when nothing listens).
pub fn finish(outcome: Result<Value, Thrown>) -> ExitCode {
    if let Some(status) = exiting() {
        return ExitCode::from(status);
    }
    if let Err(thrown) = outcome {
        return ExitCode::from(failed(&format!("bootstrap() threw {}", thrown.report())));
    }
    // A standalone application context listens to nothing: as Node's event loop, the
    // process runs the timers and I/O still pending, then ends.
    if state().as_ref().is_some_and(|state| state.context) {
        let never = js::promise::Promise::pending();
        crate::io::wait(&never, &mut None);
        return ExitCode::from(exiting().unwrap_or(0));
    }
    let served = crate::server::served();
    // A timer callback's uncaught exception ended it.
    if let Some(status) = exiting() {
        return ExitCode::from(status);
    }
    match served {
        None | Some(Ok(())) => ExitCode::SUCCESS,
        Some(Err(error)) => {
            eprintln!("nest-ultrafast: {error}");
            ExitCode::FAILURE
        }
    }
}

/// Runs the entry function's outcome to its end: the promise of an async function
/// settles through microtasks, timers and I/O.
pub fn settle(outcome: Result<Value, Thrown>) -> Result<Value, Thrown> {
    js::run_microtasks();
    match outcome {
        Ok(Value::Promise(promise)) => {
            let mut realm = None;
            crate::io::wait(&promise, &mut realm);
            promise.result().unwrap_or(Ok(Value::Undefined))
        }
        other => other,
    }
}

/// An operation of bootstrap code ([`call`]), as the LIR's `BootCall`.
#[derive(Clone, Copy, Debug)]
pub enum Call {
    /// `NestFactory.create()`; `cors`: the `cors` option is the argument.
    Create {
        cors: bool,
    },
    Get {
        provider: u32,
    },
    /// `app.resolve(token)`: as `Get`, through a promise.
    Resolve {
        provider: u32,
    },
    /// `app.select(module)` of a standalone application context ([`select`]).
    Select {
        missing: Option<&'static str>,
    },
    /// `app.close()` of a standalone application context ([`close`]).
    Close,
    /// `app.init()` of a standalone application context ([`init`]).
    Init,
    Site {
        site: u32,
    },
    EnableCors {
        options: bool,
    },
    Listen {
        host: bool,
        callback: bool,
    },
    Url,
    /// `app.set(setting, value)`, `app.enable/disable(setting)` (the value `true` or
    /// `false`), also on `app.getHttpAdapter().getInstance()`.
    Set {
        setting: Setting,
        /// On the Express instance (`app.getHttpAdapter().getInstance()`), outside Nest's
        /// `ExceptionsZone`.
        express: bool,
    },
    /// `app.useBodyParser(kind, options)` (`nest`) or `app.use([mounts, ]kind(options))`.
    BodyParser {
        kind: Kind,
        nest: bool,
        mounts: bool,
        options: bool,
        /// On the Express instance (`app.getHttpAdapter().getInstance()`), outside Nest's
        /// `ExceptionsZone`.
        express: bool,
    },
    /// `app.useStaticAssets(path, options)`: [`Plan::static_assets`]`[index]`.
    Static {
        index: u32,
    },
    /// `app.setBaseViewsDir(dirs)`
    Views {
        dirs: &'static [(crate::views::Base, &'static str)],
        /// The argument is an array.
        list: bool,
    },
    /// `app.setViewEngine('hbs')`
    ViewEngine,
    /// `app.setViewEngine({ engine: { handlebars }, templates })` on Fastify.
    FastifyViews {
        templates: (crate::views::Base, &'static str),
    },
    /// `app.use([path, ]fn)` of a function of the application taking `params`
    /// parameters (4: error middleware).
    Use {
        mounts: bool,
        params: u32,
        /// On the Express instance (`app.getHttpAdapter().getInstance()`), outside Nest's
        /// `ExceptionsZone`.
        express: bool,
    },
    /// `app.use([path, ]helmet(options))`: the header changes the build worked out.
    Helmet {
        mounts: bool,
        headers: &'static [(&'static str, Option<&'static str>)],
        /// On the Express instance (`app.getHttpAdapter().getInstance()`), outside Nest's
        /// `ExceptionsZone`.
        express: bool,
    },
    /// `app.use([path, ]cookieParser(secret))`
    CookieParser {
        mounts: bool,
        secret: bool,
        /// On the Express instance (`app.getHttpAdapter().getInstance()`), outside Nest's
        /// `ExceptionsZone`.
        express: bool,
    },
    /// `app.useWebSocketAdapter(new WsAdapter(app, options))`
    WebSocketAdapter {
        options: bool,
    },
    /// `next()` / `next(err)` of the application's middleware.
    Next {
        error: bool,
    },
    /// `SwaggerModule.createDocument(app, ...)`: [`SwaggerPlan::documents`]`[index]`.
    SwaggerDocument {
        index: u32,
    },
    /// `SwaggerModule.setup(path, app, ...)`: [`SwaggerPlan::setups`]`[index]`.
    Swagger {
        index: u32,
    },
}

impl Call {
    /// How many values the call takes: the application (all but `Create`), then the
    /// arguments.
    pub fn arity(self) -> usize {
        match self {
            Call::Create { cors } => usize::from(cors),
            Call::Get { .. }
            | Call::Resolve { .. }
            | Call::Select { .. }
            | Call::Close
            | Call::Init
            | Call::Site { .. }
            | Call::Url
            | Call::Static { .. }
            | Call::Views { .. }
            | Call::ViewEngine
            | Call::FastifyViews { .. }
            | Call::SwaggerDocument { .. }
            | Call::Swagger { .. } => 1,
            Call::EnableCors { options } | Call::WebSocketAdapter { options } => {
                1 + usize::from(options)
            }
            Call::Listen { host, callback } => 2 + usize::from(host) + usize::from(callback),
            Call::Set { .. } => 2,
            Call::BodyParser {
                mounts, options, ..
            } => 1 + usize::from(mounts) + usize::from(options),
            Call::Use { mounts, .. } => 2 + usize::from(mounts),
            Call::Helmet { mounts, .. } => 1 + usize::from(mounts),
            Call::CookieParser { mounts, secret, .. } => {
                1 + usize::from(mounts) + usize::from(secret)
            }
            Call::Next { error } => usize::from(error),
        }
    }
}

/// Runs `call` with its [`Call::arity`] values, in the order the code computed them.
/// `NestFactory.create()` and the synchronous methods of Nest's application run in its
/// `ExceptionsZone` ([`zoned`]); `app.listen()` and `app.resolve()` are async (a throw
/// rejects their promise), and the Express instance's methods and `next()` are no
/// methods of Nest's application.
pub fn call(call: Call, args: Vec<Value>) -> Result<Value, Thrown> {
    let mut args = args.into_iter();
    let mut next = || args.next().unwrap_or(Value::Undefined);
    match call {
        Call::Create { cors } => create(cors.then(&mut next)),
        // A context `app.select()` returned is no exception proxy: no zone.
        Call::Get { provider } => {
            let receiver = next();
            zoned_if(!selected(&receiver), get(provider))
        }
        Call::Select { missing } => {
            let receiver = next();
            zoned_if(!selected(&receiver), select(missing))
        }
        // Async: a throw would be a rejection, never the zone's.
        Call::Close => {
            next();
            close()
        }
        Call::Init => init(next()),
        Call::Resolve { provider } => {
            next();
            resolve(provider)
        }
        Call::Site { site: index } => {
            next();
            zoned(site(index))
        }
        Call::EnableCors { options } => {
            next();
            zoned(enable_cors(options.then(&mut next)))
        }
        Call::Listen { host, callback } => {
            next();
            let port = next();
            let host = host.then(&mut next);
            let callback = match callback.then(&mut next) {
                None => None,
                Some(value) => Some(value.as_function().ok_or_else(|| {
                    Thrown::unsupported(
                        "a callback of `app.listen()` that is no function".to_owned(),
                    )
                })?),
            };
            listen(port, host, callback)
        }
        Call::Url => {
            next();
            url()
        }
        Call::Set { setting, express } => {
            next();
            zoned_if(!express, set(setting, &next()))
        }
        Call::BodyParser {
            kind,
            nest,
            mounts,
            options,
            express,
        } => {
            next();
            let mounts = mounts.then(&mut next);
            let options = options.then(&mut next);
            body_parser(kind, nest, express, mounts, options)
        }
        Call::Static { index } => {
            next();
            zoned(static_assets(index))
        }
        Call::Views { dirs, list } => {
            crate::views::set_dirs(dirs, list);
            Ok(next())
        }
        Call::ViewEngine => {
            crate::views::set_engine();
            Ok(next())
        }
        Call::FastifyViews { templates } => {
            next();
            let templates = templates.0.path(templates.1);
            zoned(on_fastify("`app.setViewEngine()`", |setup| {
                setup.view_engine(&templates)
            }))
        }
        Call::Use {
            mounts,
            params,
            express,
        } => {
            next();
            let mounts = mounts.then(&mut next);
            let function = next();
            zoned_if(
                !express,
                function
                    .as_function()
                    .ok_or_else(|| {
                        Thrown::unsupported(
                            "a middleware of `app.use()` that is no function".to_owned(),
                        )
                    })
                    .and_then(|function| {
                        use_middleware(
                            "`app.use(middleware)`",
                            mounts,
                            Middleware::App { function, params },
                        )
                    }),
            )
        }
        Call::Helmet {
            mounts,
            headers,
            express,
        } => {
            next();
            let mounts = mounts.then(&mut next);
            let changes = headers
                .iter()
                .map(|&(name, value)| match value {
                    Some(value) => HeaderChange::Set(name.to_owned(), value.to_owned()),
                    None => HeaderChange::Remove(name.to_owned()),
                })
                .collect();
            zoned_if(
                !express,
                use_middleware("`app.use(helmet())`", mounts, Middleware::Headers(changes)),
            )
        }
        Call::CookieParser {
            mounts,
            secret,
            express,
        } => {
            next();
            let mounts = mounts.then(&mut next);
            let secret = secret.then(&mut next);
            // `cookieParser(secret)` runs before `app.use()`: outside the zone.
            let parser = crate::packages::cookie_parser::CookieParser::new(secret.as_ref())?;
            zoned_if(
                !express,
                use_middleware(
                    "`app.use(cookieParser())`",
                    mounts,
                    Middleware::Cookies(parser),
                ),
            )
        }
        Call::WebSocketAdapter { options } => {
            next();
            zoned(web_socket_adapter(
                options.then(&mut next).unwrap_or(Value::Undefined),
            ))
        }
        Call::Next { error } => self::next(error.then(&mut next)),
        // Functions of @nestjs/swagger, not methods of Nest's application.
        Call::SwaggerDocument { index } => {
            next();
            swagger_document(index)
        }
        Call::Swagger { index } => {
            next();
            swagger_setup(index)
        }
    }
}
