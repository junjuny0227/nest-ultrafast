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

use std::{
    process::ExitCode,
    sync::{Mutex, MutexGuard, PoisonError},
};

use crate::{
    App, Host, Port, Thrown, Value,
    cors::Cors,
    di::{Container, Injected},
    js::{self, Object},
    log,
};

/// `NestFactory.create()` after the logger options: the container with every instance,
/// and what each `app.get(token)` returns (by the index the build gave it).
pub type Create = Box<dyn FnOnce() -> Result<(Container, Vec<Injected>), String>>;
/// What `app.listen()` mounts once `init()` ran: the routes and the modules' layers.
pub type Routes = Box<dyn FnOnce(&Container) -> Result<App, String>>;

/// What the backend gives the bootstrap's code before it runs.
pub struct Plan {
    pub create: Create,
    pub routes: Routes,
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
}

struct State {
    logger: Option<log::Setting>,
    buffer_logs: bool,
    sites: Vec<(&'static str, &'static str)>,
    shutdown_signals: Option<Vec<&'static str>>,
    start_failure: Option<u8>,
    container: Option<Container>,
    providers: Vec<Injected>,
    /// The sites that ran, in order.
    ran: Vec<u32>,
    /// `app.enableCors()`, then the `cors` option of `NestFactory.create()` (mounted by
    /// `init()`), each as the `cors` middleware reads its options.
    cors: Vec<Cors>,
    cors_option: Option<Cors>,
    /// What `app.getUrl()` resolves to, once the server listens.
    url: Option<String>,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

thread_local! {
    /// The backend's [`Plan::create`] and [`Plan::routes`]: code of the thread that runs
    /// the bootstrap (native closures are not `Send`).
    static HOOKS: std::cell::RefCell<(Option<Create>, Option<Routes>)> =
        const { std::cell::RefCell::new((None, None)) };
}

/// The backend's hook, taken: on the thread that started the bootstrap's code.
fn hook<T>(
    take: impl FnOnce(&mut (Option<Create>, Option<Routes>)) -> Option<T>,
    what: &str,
) -> Result<T, Thrown> {
    HOOKS.with(|hooks| take(&mut hooks.borrow_mut())).ok_or_else(|| {
        Thrown::unsupported(format!(
            "{what} runs a second time, or after the bootstrap waited for I/O or a timer (then on another thread of the binary): not supported yet"
        ))
    })
}

fn state() -> MutexGuard<'static, Option<State>> {
    STATE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Sets up what the bootstrap's code then does.
pub fn plan(plan: Plan) {
    HOOKS.with(|hooks| *hooks.borrow_mut() = (Some(plan.create), Some(plan.routes)));
    *state() = Some(State {
        logger: plan.logger,
        buffer_logs: plan.buffer_logs,
        sites: plan.sites,
        shutdown_signals: plan.shutdown_signals,
        start_failure: plan.start_failure,
        container: None,
        providers: Vec::new(),
        ran: Vec::new(),
        cors: Vec::new(),
        cors_option: None,
        url: None,
    });
}

fn with<T>(f: impl FnOnce(&mut State) -> Result<T, Thrown>) -> Result<T, Thrown> {
    let mut guard = state();
    let state = guard
        .as_mut()
        .ok_or_else(|| Thrown::unsupported("bootstrap code without a plan".to_owned()))?;
    f(state)
}

/// The value `NestFactory.create()` resolves to.
fn app_value() -> Value {
    Value::from_object(Object::app())
}

/// A start that cannot go on: the line, the `.catch()` handler's lines, then the exit
/// status Node's unhandled rejection or the handler gives.
fn fail(message: &str) -> ! {
    let status = state().as_ref().and_then(|s| s.start_failure);
    eprintln!("nest-ultrafast: {message}");
    crate::app::run_failure_handler();
    std::process::exit(status.map_or(1, i32::from));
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
    log::start(logger, buffer_logs);
    // The instances' constructors run translated code: the realm stays held.
    let (container, providers) = match make() {
        Ok(created) => created,
        Err(message) => fail(&message),
    };
    with(|state| {
        state.container = Some(container);
        state.providers = providers;
        state.cors_option = cors;
        Ok(())
    })?;
    Ok(app_value())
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
            Injected::Value(value) => value,
            object => Value::from_object(Object::injected(object)),
        })
    })
}

/// A call whose effect the build fixed (site `index`): it must run before `app.listen()`.
pub fn site(index: u32) -> Result<Value, Thrown> {
    with(|state| {
        let (what, at) = state.sites[index as usize];
        if state.url.is_some() {
            return Err(Thrown::unsupported(format!(
                "`{what}` ({at}) runs after `app.listen()`: the routes are already fixed then"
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
                "`app.enableCors()` after `app.listen()` is not supported: Express mounts it after the router then".to_owned(),
            ));
        }
        if let Some(cors) = cors {
            state.cors.push(cors);
        } else {
            // A falsy `origin`: the middleware lets every request through unchanged.
            state.cors.push(Cors::new(None));
        }
        Ok(Value::Undefined)
    })
}

/// Whether the sites that ran are the build's, each once, in order; else the refusal.
fn check_sites(state: &State) -> Result<(), String> {
    for (position, &(what, at)) in state.sites.iter().enumerate() {
        match state.ran.get(position) {
            Some(&ran) if ran as usize == position => {}
            Some(&ran) if (ran as usize) < position => {
                let (what, at) = state.sites[ran as usize];
                return Err(format!(
                    "`{what}` ({at}) runs twice: nest-ultrafast fixes what it does when it builds the application, and supports it run once"
                ));
            }
            _ => {
                return Err(format!(
                    "`{what}` ({at}) did not run before `app.listen()`, or not in source order: nest-ultrafast fixes what it does (the routes, their enhancers, the prefix) when it builds the application, so it must run exactly once, in source order"
                ));
            }
        }
    }
    if let Some(&extra) = state.ran.get(state.sites.len()) {
        let (what, at) = state.sites[extra as usize];
        return Err(format!(
            "`{what}` ({at}) runs twice: nest-ultrafast fixes what it does when it builds the application, and supports it run once"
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
    let (container, cors, signals) = with(|state| {
        if state.url.is_some() {
            return Err(Thrown::unsupported(
                "`app.listen()` runs a second time: one server per application is supported"
                    .to_owned(),
            ));
        }
        let container = state.container.take().ok_or_else(|| {
            Thrown::unsupported("`app.listen()` before `NestFactory.create()`".to_owned())
        })?;
        check_sites(state).map_err(Thrown::unsupported)?;
        let mut cors: Vec<Cors> = std::mem::take(&mut state.cors);
        cors.extend(state.cors_option.take());
        Ok((container, cors, state.shutdown_signals.take()))
    })?;
    let routes = hook(|hooks| hooks.1.take(), "`app.listen()`")?;
    if cors.len() > 1 {
        return Err(Thrown::unsupported(
            "CORS is enabled twice (`app.enableCors()` or the `cors` option of `NestFactory.create()`): only one is supported".to_owned(),
        ));
    }
    // `init()`: a hook that throws rejects `listen()`.
    if let Err(message) = container.init() {
        return Err(Thrown::error(message));
    }
    let mut app = routes(&container).map_err(Thrown::unsupported)?;
    if let Some(cors) = cors.into_iter().next() {
        app = app.cors(cors);
    }
    let port = Port::value(port).resolve().map_err(Thrown::unsupported)?;
    let host = match host {
        Some(Value::Undefined) | None => None,
        Some(value) => Host::value(value).resolve(),
    };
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
    if let Some(callback) = callback {
        // Called from the server's `'listening'` event: a throw is an uncaught
        // exception, which ends the process whatever handles the bootstrap's promise.
        if let Err(thrown) = callback.call(Vec::new()) {
            eprintln!(
                "nest-ultrafast: the callback of app.listen() threw {}",
                thrown.report()
            );
            std::process::exit(1);
        }
        js::run_microtasks();
    }
    Ok(Value::Undefined)
}

/// `await app.getUrl()`.
pub fn url() -> Result<Value, Thrown> {
    with(|state| {
        state.url.as_deref().map(Value::str).ok_or_else(|| {
            Thrown::unsupported("`app.getUrl()` before `app.listen()` is not supported".to_owned())
        })
    })
}

/// The bootstrap's code has settled with `outcome`: a rejection fails the start; else the
/// process serves until it is stopped (or ends, when nothing listens).
pub fn finish(outcome: Result<Value, Thrown>) -> ExitCode {
    if let Err(thrown) = outcome {
        fail(&format!("bootstrap() threw {}", thrown.report()));
    }
    match crate::server::served() {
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
}

impl Call {
    /// How many values the call takes: the application (all but `Create`), then the
    /// arguments.
    pub fn arity(self) -> usize {
        match self {
            Call::Create { cors } => usize::from(cors),
            Call::Get { .. } | Call::Site { .. } | Call::Url => 1,
            Call::EnableCors { options } => 1 + usize::from(options),
            Call::Listen { host, callback } => 2 + usize::from(host) + usize::from(callback),
        }
    }
}

/// Runs `call` with its [`Call::arity`] values, in the order the code computed them.
pub fn call(call: Call, args: Vec<Value>) -> Result<Value, Thrown> {
    let mut args = args.into_iter();
    let mut next = || args.next().unwrap_or(Value::Undefined);
    match call {
        Call::Create { cors } => create(cors.then(&mut next)),
        Call::Get { provider } => {
            next();
            get(provider)
        }
        Call::Site { site: index } => {
            next();
            site(index)
        }
        Call::EnableCors { options } => {
            next();
            enable_cors(options.then(&mut next))
        }
        Call::Listen { host, callback } => {
            next();
            let port = next();
            let host = host.then(&mut next);
            let callback = match callback.then(&mut next) {
                None => None,
                Some(value) => Some(value.as_function().ok_or_else(|| {
                    Thrown::unsupported("the callback of `app.listen()` is no function".to_owned())
                })?),
            };
            listen(port, host, callback)
        }
        Call::Url => {
            next();
            url()
        }
    }
}
