//! The application model that generated code builds.

use std::process::ExitCode;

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

/// What a route handler returned, already classified the way Nest's Express adapter
/// replies: objects and arrays go through `res.json`, everything else through
/// `res.send(String(value))`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reply {
    /// Sent as `text/html; charset=utf-8`.
    Text(String),
    /// Already-serialized JSON (exactly what `JSON.stringify` produced), sent as
    /// `application/json; charset=utf-8`.
    Json(String),
}

impl Reply {
    pub fn text(value: impl Into<String>) -> Self {
        Reply::Text(value.into())
    }

    pub fn json(serialized: impl Into<String>) -> Self {
        Reply::Json(serialized.into())
    }
}

type Handler = Box<dyn Fn() -> Reply + Send + Sync>;

/// One mapped route: the result of a `@Get()`/`@Post()`/... method in a controller.
pub struct Route {
    pub(crate) method: Method,
    pub(crate) path: String,
    pub(crate) status: u16,
    pub(crate) handler: Handler,
}

impl Route {
    /// `path` is the full, normalized path (`/` or `/cats/count`); `status` is the
    /// success status Nest uses for the method (201 for `POST`, 200 otherwise).
    pub fn new(
        method: Method,
        path: impl Into<String>,
        status: u16,
        handler: impl Fn() -> Reply + Send + Sync + 'static,
    ) -> Self {
        Route {
            method,
            path: path.into(),
            status,
            handler: Box::new(handler),
        }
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
        match std::env::var(env.name) {
            Err(_) => Ok(self.default),
            Ok(value) if value.is_empty() && env.empty_falls_back => Ok(self.default),
            Ok(value) => value
                .parse()
                .map_err(|_| format!("{}={value:?} is not a TCP port", env.name)),
        }
    }
}

/// A translated Nest application: its routes in Nest's registration order, and its port.
pub struct App {
    pub(crate) routes: Vec<Route>,
    port: Port,
}

impl App {
    pub fn new(port: Port) -> Self {
        App {
            routes: Vec::new(),
            port,
        }
    }

    pub fn route(mut self, route: Route) -> Self {
        self.routes.push(route);
        self
    }

    /// Listens until the process is stopped, like `await app.listen(...)`.
    pub fn run(self) -> ExitCode {
        let port = match self.port.resolve() {
            Ok(port) => port,
            Err(message) => {
                eprintln!("nest-ultrafast: {message}");
                return ExitCode::FAILURE;
            }
        };
        match crate::server::serve(self, port) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("nest-ultrafast: {error}");
                ExitCode::FAILURE
            }
        }
    }
}
