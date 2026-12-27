//! The application model that generated code builds.

use std::{process::ExitCode, sync::Arc};

use crate::{
    di::Container, dispatch::NotFound, exception::Thrown, js::Value, middleware::Layer,
    path_pattern::PathPattern, pipeline, request::Request, router::Pattern,
};

/// HTTP method of a route handler (Nest's `@Get`, `@Post`, ...).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Get,
    Post,
    Put,
    Patch,
    Delete,
}

impl Method {
    pub fn as_str(self) -> &'static str {
        match self {
            Method::Get => "GET",
            Method::Post => "POST",
            Method::Put => "PUT",
            Method::Patch => "PATCH",
            Method::Delete => "DELETE",
        }
    }

    /// Express routes a request to a handler of this method. A `HEAD` request is served
    /// by a `GET` handler, as Express does when no explicit `HEAD` route exists.
    pub(crate) fn handles(self, request_method: &str) -> bool {
        request_method == self.as_str() || (self == Method::Get && request_method == "HEAD")
    }
}

/// What a translated handler returns: the value (Nest replies `res.json` for objects
/// and arrays, `res.send(String(value))` for other values, `res.send()` for null and
/// undefined) or what it threw.
pub type Outcome = Result<Value, Thrown>;

type Handler = Box<dyn Fn(&Arc<Request>) -> Outcome + Send + Sync>;

/// One mapped route: the result of a `@Get()`/`@Post()`/... method in a controller.
pub struct Route {
    pub(crate) method: Method,
    /// The full path as mapped (`/items/:id`), for what a package logs about it.
    pub(crate) path: String,
    pub(crate) pattern: Pattern,
    pub(crate) status: u16,
    /// `@Header(name, value)` calls, in the order Nest applies them.
    pub(crate) headers: Vec<(String, String)>,
    pub(crate) handler: Handler,
    /// Whether the handler has `@Res()`, and how ([`crate::response`]).
    pub(crate) response: crate::response::Mode,
    /// `@Render(name)`: the view the handler's value is the data of ([`crate::views`]).
    pub(crate) render: Option<String>,
}

impl Route {
    /// `path` is the full, normalized path (`/`, `/cats/count` or `/cats/:id`); `status`
    /// is the success status (`@HttpCode()`, else 201 for `POST` and 200 otherwise).
    pub fn new(
        method: Method,
        path: &str,
        status: u16,
        handler: impl Fn(&Arc<Request>) -> Outcome + Send + Sync + 'static,
    ) -> Self {
        Route {
            method,
            path: path.to_owned(),
            pattern: Pattern::parse(path),
            status,
            headers: Vec::new(),
            handler: Box::new(handler),
            response: crate::response::Mode::Nest,
            render: None,
        }
    }

    /// The handler has `@Res()` (`Owned`) or `@Res({ passthrough: true })`.
    pub fn response(mut self, mode: crate::response::Mode) -> Self {
        self.response = mode;
        self
    }

    /// `@Render(view)`
    pub fn render(mut self, view: &str) -> Self {
        self.render = Some(view.to_owned());
        self
    }

    /// A route whose handler runs in Nest's pipeline: guards, interceptors, pipes
    /// ([`pipeline::run`]).
    pub fn pipeline(method: Method, path: &str, status: u16, handler: pipeline::Handler) -> Self {
        let handler = Arc::new(handler);
        Route::new(method, path, status, move |req| {
            pipeline::run(&handler, req)
        })
    }

    /// `res.setHeader(name, value)` before the handler runs (Nest's `@Header()`).
    pub fn header(mut self, name: &str, value: &str) -> Self {
        self.headers.push((name.to_owned(), value.to_owned()));
        self
    }
}

/// The port given to `app.listen(...)`.
#[derive(Clone, Debug)]
pub struct Port {
    env: Option<EnvPort>,
    default: u16,
    /// A value the bootstrap computed (`config.get('PORT')`).
    value: Option<Value>,
}

#[derive(Clone, Copy, Debug)]
struct EnvPort {
    name: &'static str,
    /// `||` falls back on an empty string too; `??` only when the variable is unset.
    empty_falls_back: bool,
}

impl Port {
    /// `app.listen(3000)`
    pub fn fixed(port: u16) -> Self {
        Port {
            env: None,
            default: port,
            value: None,
        }
    }

    /// `app.listen(process.env.PORT ?? 3000)`
    pub fn env_or(name: &'static str, default: u16) -> Self {
        Port {
            env: Some(EnvPort {
                name,
                empty_falls_back: false,
            }),
            default,
            value: None,
        }
    }

    /// `app.listen(process.env.PORT || 3000)`
    pub fn env_or_if_empty(name: &'static str, default: u16) -> Self {
        Port {
            env: Some(EnvPort {
                name,
                empty_falls_back: true,
            }),
            default,
            value: None,
        }
    }

    /// `app.listen(port)` with a value the bootstrap computed: read as Node's
    /// `server.listen(port)` reads it ([`listen_port`]).
    pub fn value(value: Value) -> Self {
        Port {
            env: None,
            default: 0,
            value: Some(value),
        }
    }

    pub(crate) fn resolve(self) -> Result<u16, String> {
        if let Some(value) = &self.value {
            return listen_port(value);
        }
        let Some(env) = self.env else {
            return Ok(self.default);
        };
        match crate::env::var(env.name) {
            None => Ok(self.default),
            Some(value) if value.is_empty() && env.empty_falls_back => Ok(self.default),
            Some(value) => value
                .parse()
                .map_err(|_| format!("{}={value:?} is not a TCP port", env.name)),
        }
    }
}

/// The port `server.listen(port)` of Node listens on for a JavaScript value (0: one the
/// system picks): `undefined` and `null` take any port, a number must be an integer
/// from 0 to 65535, a string that `Number()` reads as such a number is that number. A
/// string that is no number at least 0 is a Unix socket's path for Node, which the
/// binary does not listen on; anything else is Node's `TypeError`.
pub fn listen_port(value: &Value) -> Result<u16, String> {
    let bad = |received: String| {
        Err(format!(
            "RangeError [ERR_SOCKET_BAD_PORT]: options.port should be >= 0 and < 65536. Received {received}."
        ))
    };
    let number = |value: &Value| match crate::js::to_number(value) {
        Ok(Value::Number(n)) => n,
        _ => f64::NAN,
    };
    // `validatePort`: `+port !== (+port >>> 0) || port > 0xFFFF`.
    let valid = |n: f64| n.is_finite() && n >= 0.0 && n.fract() == 0.0 && n <= 65535.0;
    match value {
        Value::Undefined | Value::Null => Ok(0),
        Value::Number(n) if valid(*n) => Ok(*n as u16),
        Value::Number(n) => bad(format!(
            "type number ({})",
            crate::js::inspect::inspect(&Value::Number(*n)).to_string_lossy()
        )),
        Value::String(text) => {
            let n = number(value);
            let shown = text.to_string_lossy();
            // `isPipeName()`: `Number(port) >= 0` is false.
            if n.is_nan() || n < 0.0 {
                return Err(format!(
                    "the port {shown:?} is no number, so Node would listen on a Unix socket of that name, which the binary does not do"
                ));
            }
            if is_js_blank(&shown) || !valid(n) {
                return bad(format!("type string ('{shown}')"));
            }
            Ok(n as u16)
        }
        other => Err(format!(
            "TypeError [ERR_INVALID_ARG_VALUE]: The argument 'options' is invalid. Received {{ port: {} }}",
            crate::js::inspect::inspect(other).to_string_lossy()
        )),
    }
}

/// `string.trim().length === 0`, with JavaScript's white space and line terminators.
fn is_js_blank(text: &str) -> bool {
    text.chars().all(|c| {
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
    })
}

/// The host given to `app.listen(port, host)`.
#[derive(Clone, Debug)]
pub struct Host {
    env: Option<EnvPort>,
    default: Option<&'static str>,
    /// A value the bootstrap computed: Node takes a string as the host and ignores
    /// anything else.
    value: Option<Value>,
}

impl Host {
    /// `app.listen(port, '0.0.0.0')`
    pub fn fixed(host: &'static str) -> Self {
        Host {
            env: None,
            default: Some(host),
            value: None,
        }
    }

    /// `app.listen(port, process.env.HOST ?? '0.0.0.0')` (`default` none:
    /// `process.env.HOST` alone; `empty_falls_back`: `||`).
    pub fn env(name: &'static str, default: Option<&'static str>, empty_falls_back: bool) -> Self {
        Host {
            env: Some(EnvPort {
                name,
                empty_falls_back,
            }),
            default,
            value: None,
        }
    }

    /// `app.listen(port, host)` with a value the bootstrap computed.
    pub fn value(value: Value) -> Self {
        Host {
            env: None,
            default: None,
            value: Some(value),
        }
    }

    /// The host to listen on; `None` (unset or empty, as Node reads it): every interface.
    pub(crate) fn resolve(self) -> Option<String> {
        if let Some(value) = self.value {
            return match value {
                Value::String(text) => Some(text.to_string_lossy()).filter(|h| !h.is_empty()),
                _ => None,
            };
        }
        let host = match self.env {
            None => self.default.map(str::to_owned),
            Some(env) => match crate::env::var(env.name) {
                None => self.default.map(str::to_owned),
                Some(value) if value.is_empty() && env.empty_falls_back => {
                    self.default.map(str::to_owned)
                }
                Some(value) => Some(value),
            },
        };
        host.filter(|host| !host.is_empty())
    }
}

/// `bootstrap().catch(handler)` that ends with `process.exit()`: the status.
#[derive(Clone, Copy, Debug)]
pub(crate) struct StartFailure {
    pub(crate) status: u8,
}

type FailureHandler = Box<dyn FnOnce() + Send>;

/// The `Logger` lines of the `.catch()` handler of `bootstrap()`, once set.
static FAILURE_HANDLER: std::sync::Mutex<Option<FailureHandler>> = std::sync::Mutex::new(None);

/// `bootstrap().catch(handler)`: what the handler writes before its `process.exit()`,
/// run once if the start fails from here on (`NestFactory.create()` on).
pub fn on_failed_start(handler: impl FnOnce() + Send + 'static) {
    *FAILURE_HANDLER
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(Box::new(handler));
}

/// A failed start: the `.catch()` handler's lines, if it has any, with the realm held.
pub fn failed_start() {
    let _realm = crate::realm::enter();
    run_failure_handler();
}

/// [`failed_start`] where the realm is already held.
pub(crate) fn run_failure_handler() {
    let handler = FAILURE_HANDLER
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .take();
    if let Some(handler) = handler {
        handler();
    }
}

/// Value `index` of the `[port, host]` array the statements before `app.listen()`
/// return (`undefined` for anything else).
pub fn listen_arg(values: &Value, index: usize) -> Value {
    match values {
        Value::Array(items) => items
            .borrow()
            .get(index)
            .cloned()
            .unwrap_or(Value::Undefined),
        _ => Value::Undefined,
    }
}

/// A translated Nest application: its routes in Nest's registration order, and its port.
pub struct App {
    pub(crate) routes: Vec<Route>,
    port: Port,
    host: Option<Host>,
    pub(crate) cors: Option<crate::cors::Cors>,
    pub(crate) start_failure: Option<StartFailure>,
    pub(crate) listening: Option<Listening>,
    pub(crate) shutdown: Option<Shutdown>,
    pub(crate) not_found: NotFound,
    /// Middleware that modules register in `onModuleInit`, in Nest's hook order.
    pub(crate) layers: Vec<Box<dyn Layer>>,
    /// What Express runs before the router, when the bootstrap's code mounted it
    /// ([`crate::boot`]); else [`crate::dispatch::default_stages`] of `cors`.
    pub(crate) stages: Option<Vec<crate::dispatch::Stage>>,
    /// `new FastifyAdapter()`: what answers instead of Express (whose `cors`, `layers`,
    /// `stages` and `not_found` are then unused).
    pub(crate) fastify: Option<crate::fastify::Setup>,
    /// The gateways of `WsAdapter`.
    pub(crate) websockets: Option<crate::server::Gateways>,
}

/// `app.enableShutdownHooks()`: the container whose hooks run, and the signals.
pub(crate) struct Shutdown {
    pub(crate) container: Container,
    pub(crate) signals: Vec<&'static str>,
}

/// What `bootstrap()` does after `await app.listen()`, given `await app.getUrl()`.
pub(crate) type Listening = Box<dyn FnOnce(&str) -> Result<Value, Thrown> + Send>;

impl App {
    pub fn new(port: Port) -> Self {
        App {
            routes: Vec::new(),
            port,
            host: None,
            cors: None,
            start_failure: None,
            listening: None,
            shutdown: None,
            not_found: NotFound::Nest,
            layers: Vec::new(),
            stages: None,
            fastify: None,
            websockets: None,
        }
    }

    /// The application runs on Fastify.
    pub(crate) fn fastify(mut self, setup: Option<crate::fastify::Setup>) -> Self {
        self.fastify = setup;
        self
    }

    /// `app.useWebSocketAdapter(new WsAdapter(app))`, and the gateways.
    pub fn websockets(mut self, setup: crate::ws::Setup) -> Self {
        self.websockets = Some(crate::server::Gateways::Closed(setup));
        self
    }

    /// The same, with the ports of the gateways' own open.
    pub(crate) fn gateways(mut self, open: Option<crate::server::WebSockets>) -> Self {
        self.websockets = open.map(crate::server::Gateways::Open);
        self
    }

    /// What runs before the router, in order (the bootstrap's code mounted it).
    pub(crate) fn stages(mut self, stages: Vec<crate::dispatch::Stage>) -> Self {
        self.stages = Some(stages);
        self
    }

    /// `app.setGlobalPrefix(prefix, { exclude })` for requests no route matches: Nest
    /// answers under `prefix` (normalized: a leading slash, no trailing one) and on the
    /// `excluded` routes' paths, Express everywhere else. The routes' own paths already
    /// carry the prefix.
    pub fn global_prefix(self, prefix: &str, excluded: &[&str]) -> Self {
        self.global_prefix_written(prefix, prefix, excluded)
    }

    /// [`App::global_prefix`] with the prefix as the application wrote it (`'api'`,
    /// `'api/v1/'`): `@nestjs/platform-express` before 12.0.2 mounts Nest's not-found
    /// handler at `written` itself, with Express's `app.use(written, router)`, which never
    /// matches a path when `written` has no leading slash
    /// ([`crate::releases::Releases::prefix_not_found`]).
    pub fn global_prefix_written(mut self, written: &str, prefix: &str, excluded: &[&str]) -> Self {
        let parse = |path: &str| {
            PathPattern::parse(path).unwrap_or_else(|error| {
                panic!("the translator only emits valid paths ({path:?}: {error})")
            })
        };
        // Router 2's `loosen()`: `app.use()` matches its path without trailing slashes.
        let loosened = if written == "/" {
            written
        } else {
            written.trim_end_matches('/')
        };
        self.not_found = NotFound::Prefixed {
            prefix: parse(prefix),
            written: (written != prefix).then(|| parse(loosened)),
            excluded: excluded.iter().map(|path| parse(path)).collect(),
        };
        self
    }

    /// `app.enableShutdownHooks(signals)`: on one of `signals` (already resolved as
    /// Nest does: its default list, upper-cased, without duplicates), the app shuts
    /// down as Nest's `close(signal)` does and the process then ends by that signal.
    pub fn enable_shutdown_hooks(mut self, container: Container, signals: &[&'static str]) -> Self {
        self.shutdown = Some(Shutdown {
            container,
            signals: signals.to_vec(),
        });
        self
    }

    /// The statements after `await app.listen(...)`, such as
    /// ``console.log(`Application is running on: ${await app.getUrl()}`)``; they get
    /// the URL `app.getUrl()` resolves to.
    pub fn after_listen(
        mut self,
        f: impl FnOnce(&str) -> Result<Value, Thrown> + Send + 'static,
    ) -> Self {
        self.listening = Some(Box::new(f));
        self
    }

    /// What a module's `onModuleInit` mounts with `app.use()`/`app.get()`: Express
    /// layers after every route and before Nest's not-found handler, in the order the
    /// modules' hooks run ([`crate::middleware`]).
    pub fn layers(mut self, layers: Vec<Box<dyn Layer>>) -> Self {
        self.layers.extend(layers);
        self
    }

    /// The port of `app.listen(port)`, once the bootstrap computed it.
    pub fn port(mut self, port: Port) -> Self {
        self.port = port;
        self
    }

    /// `app.listen(port, host)`
    pub fn host(mut self, host: Host) -> Self {
        self.host = Some(host);
        self
    }

    /// `app.enableCors(options)`, or the `cors` option of `NestFactory.create()`.
    pub fn cors(mut self, cors: crate::cors::Cors) -> Self {
        self.cors = Some(cors);
        self
    }

    /// `bootstrap().catch(handler)` whose handler ends with `process.exit()`: a failed
    /// start, before or after the application listens, ends the process with `status`.
    pub fn on_start_failure(mut self, status: u8) -> Self {
        self.start_failure = Some(StartFailure { status });
        self
    }

    /// The exit status of a start that failed before the application listens: 1, from
    /// Node's unhandled rejection, or the `.catch()` handler's.
    pub(crate) fn failure_status(start_failure: Option<StartFailure>) -> ExitCode {
        start_failure.map_or(ExitCode::FAILURE, |failure| ExitCode::from(failure.status))
    }

    pub fn route(mut self, route: Route) -> Self {
        self.routes.push(route);
        self
    }

    /// Listens until the process is stopped, like `await app.listen(...)`.
    pub fn run(self) -> ExitCode {
        let failure = App::failure_status(self.start_failure);
        let port = match self.port.clone().resolve() {
            Ok(port) => port,
            Err(message) => {
                eprintln!("nest-ultrafast: {message}");
                failed_start();
                return failure;
            }
        };
        let host = self.host.clone().and_then(Host::resolve);
        match crate::server::serve(self, port, host) {
            Ok(None) => ExitCode::SUCCESS,
            Ok(Some(status)) => ExitCode::from(status),
            Err(error) => {
                eprintln!("nest-ultrafast: {error}");
                failed_start();
                failure
            }
        }
    }
}
