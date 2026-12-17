//! Express middleware after Nest's routes.
//!
//! Nest's `init()` maps the controllers' routes, then calls `onModuleInit` on every
//! module, then mounts its own not-found and error handlers. A package whose module
//! calls `app.use(...)` or `app.get(...)` in its `onModuleInit` (`@nestjs/serve-static`
//! does) therefore puts its middleware between the two: it sees every request that no
//! route answered, before Nest's 404. This module is Express's model of that part of
//! the stack, without knowing any package: a [`Layer`] is one `app.use`/`app.get`
//! entry, and the dispatcher runs the layers in registration order with Express's
//! rules (an error skips ordinary middleware and goes to error middleware, which takes
//! four arguments). The packages themselves live in [`crate::packages`].

use crate::{exception::Thrown, express::Outgoing};

/// What a layer did with the request: Express's `next()`, `next(err)`, or an answer.
pub enum Flow {
    /// `next()`: the next layer gets the request.
    Next,
    /// `next(err)`: only error middleware runs from here on.
    Error(Error),
    /// The layer sent the response.
    Done(Outgoing),
}

/// An error passed down the stack with `next(err)`.
#[derive(Clone, Debug)]
pub enum Error {
    /// An `http-errors` error, such as the ones `send` raises for a missing file.
    Http(HttpError),
    /// Another error that Nest's `ExpressAdapter.mapException` turns into `thrown`: a
    /// body parser's `SyntaxError`, or the `URIError` Express's router raises for a
    /// route parameter that does not decode. `message` is its `err.message`.
    Mapped { message: String, thrown: Thrown },
    /// A Nest `HttpException`, or another thrown value.
    Thrown(Thrown),
}

impl Error {
    /// `err.message`
    pub fn message(&self) -> Option<&str> {
        match self {
            Error::Http(error) => Some(&error.message),
            Error::Mapped { message, .. } => Some(message),
            Error::Thrown(Thrown::Error(error)) => Some(error.text()),
            Error::Thrown(_) => None,
        }
    }

    /// `new HttpException(...)` was thrown, rather than an `Error` that Nest maps.
    pub fn is_http_exception(&self) -> bool {
        matches!(self, Error::Thrown(Thrown::Http { .. }))
    }

    /// The router's `URIError` for a parameter that does not decode, as Nest maps it.
    pub fn bad_param(raw: &str) -> Error {
        let message = format!("Failed to decode param '{raw}'");
        Error::Mapped {
            thrown: Thrown::bad_request_message(crate::js::Value::str(&message)),
            message,
        }
    }
}

/// An error made by `http-errors`' `createError(status, [err], [props])`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HttpError {
    pub status: u16,
    /// The status text, or the wrapped error's own message.
    pub message: String,
    /// `err.expose`: `false` for 5xx and for the file system errors `send` wraps.
    pub expose: bool,
    /// `err.code` of a wrapped Node error (`ENOENT`, `ENOTDIR`, ...).
    pub code: Option<String>,
}

impl HttpError {
    /// `createError(status)`: the status text as the message, exposed below 500.
    pub fn new(status: u16) -> Self {
        HttpError {
            status,
            message: status_text(status).unwrap_or("Unknown Error").to_owned(),
            expose: status < 500,
            code: None,
        }
    }
}

/// The response object while it passes through the stack: what earlier layers set
/// with `res.setHeader()`. A later reply (Nest's exception filter, `res.send`) keeps
/// these headers unless it sets them itself.
#[derive(Clone, Debug, Default)]
pub struct Response {
    pub headers: Vec<(String, String)>,
}

/// A change helmet's middleware makes to the response (`res.setHeader(name, value)`,
/// `res.removeHeader(name)`), in the order it makes them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HeaderChange {
    Set(String, String),
    Remove(String),
}

/// What the application mounts with `app.use()` besides body parsers and static files.
pub enum Middleware {
    /// A function of the application, `(req, res, next)` or, with four parameters,
    /// `(err, req, res, next)`.
    App {
        function: crate::js::function::Function,
        params: u32,
    },
    /// `helmet(options)`: the same header changes for every request.
    Headers(Vec<HeaderChange>),
    /// `cookieParser(secret)`
    Cookies(crate::packages::cookie_parser::CookieParser),
}

/// One `app.use(fn)` or `app.get(path, fn)` entry of the Express stack.
pub trait Layer: Send + Sync {
    /// `(req, res, next)`, for a request no earlier layer answered. Error middleware
    /// keeps the default, which Express never calls without an error.
    fn handle(&self, _request: &crate::express::RequestHead, _response: &mut Response) -> Flow {
        Flow::Next
    }

    /// `(err, req, res, next)`, while an error is pending. Ordinary middleware keeps
    /// the default: Express skips it and the error goes on. A route's path is still
    /// matched (and its parameters decoded), but the first error stays the pending one.
    fn handle_error(
        &self,
        error: Error,
        _request: &crate::express::RequestHead,
        _response: &mut Response,
    ) -> Flow {
        Flow::Error(error)
    }

    /// The methods of a route whose path matches the request: router 2 answers an
    /// `OPTIONS` request that no layer answered with them (`sendOptionsResponse`).
    fn allows(&self, _request: &crate::express::RequestHead) -> &'static [&'static str] {
        &[]
    }
}

/// Node's `http.STATUS_CODES` (and `statuses`' messages, which agree for these codes).
pub fn status_text(status: u16) -> Option<&'static str> {
    Some(match status {
        400 => "Bad Request",
        401 => "Unauthorized",
        402 => "Payment Required",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        406 => "Not Acceptable",
        407 => "Proxy Authentication Required",
        408 => "Request Timeout",
        409 => "Conflict",
        410 => "Gone",
        411 => "Length Required",
        412 => "Precondition Failed",
        413 => "Payload Too Large",
        414 => "URI Too Long",
        415 => "Unsupported Media Type",
        416 => "Range Not Satisfiable",
        417 => "Expectation Failed",
        418 => "I'm a Teapot",
        421 => "Misdirected Request",
        422 => "Unprocessable Entity",
        423 => "Locked",
        424 => "Failed Dependency",
        425 => "Too Early",
        426 => "Upgrade Required",
        428 => "Precondition Required",
        429 => "Too Many Requests",
        431 => "Request Header Fields Too Large",
        451 => "Unavailable For Legal Reasons",
        500 => "Internal Server Error",
        501 => "Not Implemented",
        502 => "Bad Gateway",
        503 => "Service Unavailable",
        504 => "Gateway Timeout",
        505 => "HTTP Version Not Supported",
        506 => "Variant Also Negotiates",
        507 => "Insufficient Storage",
        508 => "Loop Detected",
        509 => "Bandwidth Limit Exceeded",
        510 => "Not Extended",
        511 => "Network Authentication Required",
        _ => return None,
    })
}
