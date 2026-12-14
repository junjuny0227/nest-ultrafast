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
        }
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
#[derive(Clone, Copy, Debug)]
pub struct Port {
    env: Option<EnvPort>,
    default: u16,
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
        }
    }

    pub(crate) fn resolve(self) -> Result<u16, String> {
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

/// The host given to `app.listen(port, host)`.
#[derive(Clone, Copy, Debug)]
pub struct Host {
    env: Option<EnvPort>,
    default: Option<&'static str>,
}

impl Host {
    /// `app.listen(port, '0.0.0.0')`
    pub fn fixed(host: &'static str) -> Self {
        Host {
            env: None,
            default: Some(host),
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
        }
    }

    /// The host to listen on; `None` (unset or empty, as Node reads it): every interface.
    pub(crate) fn resolve(self) -> Option<String> {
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
        }
    }

    /// `app.setGlobalPrefix(prefix, { exclude })` for requests no route matches: Nest
    /// answers under `prefix` (normalized: a leading slash, no trailing one) and on the
    /// `excluded` routes' paths, Express everywhere else. The routes' own paths already
    /// carry the prefix.
    pub fn global_prefix(mut self, prefix: &str, excluded: &[&str]) -> Self {
        let parse = |path: &str| {
            PathPattern::parse(path).unwrap_or_else(|error| {
                panic!("the translator only emits valid paths ({path:?}: {error})")
            })
        };
        self.not_found = NotFound::Prefixed {
            prefix: parse(prefix),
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
        let port = match self.port.resolve() {
            Ok(port) => port,
            Err(message) => {
                eprintln!("nest-ultrafast: {message}");
                return failure;
            }
        };
        let host = self.host.and_then(Host::resolve);
        match crate::server::serve(self, port, host) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("nest-ultrafast: {error}");
                failure
            }
        }
    }
}
