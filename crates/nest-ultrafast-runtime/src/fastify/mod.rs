//! Nest on `@nestjs/platform-fastify` (Fastify 5): what answers a request instead of
//! [`crate::dispatch`], Express's counterpart, when the application was created with
//! `new FastifyAdapter()`.
//!
//! The two adapters share what is Nest's or the application's own (the route's pipeline,
//! exceptions, logging, the listener) and nothing of what the HTTP framework decides:
//!
//! - [`router`]: find-my-way's matching (case-sensitive, no optional trailing slash,
//!   static before parameter, `maxParamLength`, malformed URLs);
//! - [`body`]: the content type parsers and their errors;
//! - [`query`]: fast-querystring, for `request.query` and form bodies;
//! - [`reply`]: `reply.send()` (content types, lengths, `HEAD`);
//! - [`files`]: `app.useStaticAssets()`, a route of @fastify/static;
//! - [`views`]: `app.setViewEngine()` and `@Render()`, @fastify/view on Handlebars;
//! - [`listen`]: the port and the addresses `app.listen()` binds.
//!
//! The rows were measured on `@nestjs/platform-fastify` 12.6.2 to 12.7.6 (fastify 5.12.8
//! and 5.12.10); the build refuses older releases.

use std::sync::Arc;

use tokio::sync::oneshot;

use crate::{
    Method, Route,
    dispatch::{Dispatched, log_thrown},
    exception::Thrown,
    express::{Outgoing, RequestHead},
    js::{self, Value, promise::Settled},
    log,
    packages::{FsPath, serve_static},
    payload::{Read, Wanted},
    realm,
    request::Request,
};

pub mod body;
pub mod files;
pub(crate) mod listen;
pub mod mime;
mod mime_table;
pub mod query;
mod reply;
pub mod router;
pub(crate) mod views;

/// The installed Fastify, as switches of what changed inside the supported range.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options {
    /// fastify 5.12.10 (`@nestjs/platform-fastify` 12.7.2): a `Content-Type` whose
    /// parameters do not parse is no valid one (415); before, what does not parse is
    /// skipped.
    pub strict_media_type: bool,
}

/// What the bootstrap registers on the Fastify instance before it listens.
pub(crate) struct Setup {
    pub(crate) options: Options,
    mounts: Vec<files::Mount>,
    views: Option<views::Views>,
}

impl Setup {
    pub(crate) fn new(options: Options) -> Setup {
        Setup {
            options,
            mounts: Vec::new(),
            views: None,
        }
    }

    /// `app.useStaticAssets(options)`
    pub(crate) fn mount(&mut self, options: &serve_static::Options) -> Result<(), Thrown> {
        let mount = files::Mount::new(options)?;
        if self.mounts.iter().any(|m| m.prefix() == mount.prefix()) {
            return Err(Thrown::unsupported(format!(
                "a second `app.useStaticAssets()` with the prefix `{}` (Fastify declares its route once)",
                mount.prefix()
            )));
        }
        self.mounts.push(mount);
        Ok(())
    }

    /// `app.setViewEngine({ engine: { handlebars }, templates })`
    pub(crate) fn view_engine(&mut self, templates: &FsPath) -> Result<(), Thrown> {
        if self.views.is_some() {
            return Err(Thrown::unsupported(
                "a second `app.setViewEngine()` (Fastify decorates its reply once)".to_owned(),
            ));
        }
        self.views = Some(views::Views::new(templates));
        Ok(())
    }
}

/// The routes of an application on Fastify.
pub(crate) struct Service {
    options: Options,
    mounts: Vec<files::Mount>,
    views: Option<views::Views>,
    routes: Vec<Route>,
    router: router::Router,
}

impl Service {
    pub(crate) fn new(setup: Setup, routes: Vec<Route>) -> Service {
        let Setup {
            options,
            mounts,
            views,
        } = setup;
        let mut router = router::Router::default();
        for (index, route) in routes.iter().enumerate() {
            router.on(route.method.as_str(), &route.path, index);
            // `exposeHeadRoutes`: every GET route answers HEAD too.
            if route.method == Method::Get {
                router.on("HEAD", &route.path, index);
            }
        }
        // The routes of the mounts come after the application's in the numbering.
        for (index, mount) in mounts.iter().enumerate() {
            for method in ["HEAD", "GET"] {
                router.on_prefix(method, mount.prefix(), routes.len() + index);
            }
        }
        Service {
            options,
            mounts,
            views,
            routes,
            router,
        }
    }

    /// The router and what Fastify decides about the body from the head.
    fn begin(&self, request: &RequestHead) -> Begun {
        if request.absolute.is_some() {
            return Begun::Answer(reply_thrown(
                request,
                &[],
                &Thrown::unsupported(
                    "a request target in absolute-form (`GET http://host/path`) on Fastify"
                        .to_owned(),
                ),
            ));
        }
        let found = match self.router.find(&request.method, &request.original_url) {
            router::Found::Route(found) => Some(found),
            router::Found::None => None,
            router::Found::BadUrl => {
                let message = format!("'{}' is not a valid url component", request.original_url);
                return Begun::Answer(reply::framework_error(
                    request,
                    400,
                    "FST_ERR_BAD_URL",
                    &message,
                ));
            }
            router::Found::ParamTooLong(path) => {
                let message = format!("'{path}' is exceeding the max param length");
                return Begun::Answer(reply::framework_error(
                    request,
                    414,
                    "FST_ERR_MAX_PARAM_LENGTH",
                    &message,
                ));
            }
        };
        let mount = found
            .as_ref()
            .and_then(|found| self.mounts.get(found.index.checked_sub(self.routes.len())?));
        if let Some(mount) = mount {
            return Begun::Answer(match mount.answer(request) {
                files::Served::Reply(outgoing) => outgoing,
                files::Served::NotFound => not_found(request),
                files::Served::Error(thrown, headers) => reply_thrown(request, &headers, &thrown),
                files::Served::ServerError(thrown) => {
                    reply_thrown(request, &[], &files::server_error(&thrown, request))
                }
            });
        }
        match body::check(request, found.is_none(), self.options) {
            Ok(None) => Begun::Handle(found, Value::Undefined),
            Ok(Some(parser)) => Begun::Read(found, parser),
            Err(refused) => Begun::Answer(refuse_body(request, &refused)),
        }
    }

    /// The route, or Nest's not-found handler.
    fn handle(
        self: &Arc<Self>,
        request: &RequestHead,
        request_log: Option<Arc<dyn log::RequestLog>>,
        found: Option<router::Matched>,
        body: Value,
    ) -> Dispatched {
        // `requireNonEmptyParams()`: find-my-way matches an empty segment for a
        // parameter, which Nest hands to the not-found handler, after the body was read.
        let found = found.filter(|found| found.params.iter().all(|(_, value)| !value.is_empty()));
        let Some(router::Matched {
            index,
            params,
            query,
        }) = found
        else {
            return Dispatched::Ready(not_found(request));
        };
        let route = &self.routes[index];
        let input = Arc::new(
            Request::fastify(
                request.clone(),
                params,
                Value::from_object(query::of_request(&query)),
                body,
            )
            .with_route(route.status, &route.headers),
        );
        input.know_self();
        // From the guards to `reply.send()`, and through every microtask the handler
        // causes, Node runs the request without another request's code in between.
        let _realm = realm::enter();
        let outcome = (route.handler)(&input);
        js::run_microtasks();
        let answer = {
            let (request, status, route_headers) =
                (request.clone(), route.status, route.headers.clone());
            let path = route.path.clone();
            let view = route.render.clone();
            let service = Arc::clone(self);
            move |settled: Settled| {
                let _scope = log::scope(request_log.clone());
                let headers = input.reply_headers(&route_headers);
                let outgoing = match settled {
                    Ok(value) => match &view {
                        None => reply::send(&request, status, &headers, &value),
                        Some(view) => service
                            .render(view, &value)
                            .map(|html| reply::html(&request, status, &headers, html)),
                    }
                    .unwrap_or_else(|thrown| reply_thrown(&request, &headers, &thrown)),
                    Err(thrown) => reply_thrown(&request, &headers, &thrown),
                };
                if let Some(request_log) = &request_log {
                    request_log.routed(&request.method, &path);
                }
                outgoing
            }
        };
        match outcome {
            Ok(Value::Promise(promise)) => match promise.result() {
                Some(settled) => Dispatched::Ready(answer(settled)),
                // Waiting for a timer or for I/O, as in `dispatch::start`.
                None if crate::io::anything_pending() => {
                    let (send, receive) = oneshot::channel();
                    promise.then(move |settled| {
                        let _ = send.send(answer(settled));
                    });
                    Dispatched::Pending(receive)
                }
                None => Dispatched::Ready(answer(Err(Thrown::unsupported(
                    "a handler whose promise never settles".to_owned(),
                )))),
            },
            other => Dispatched::Ready(answer(other)),
        }
    }

    /// `reply.view(view, value)`
    fn render(&self, view: &str, value: &Value) -> Result<js::JsString, Thrown> {
        match &self.views {
            Some(views) => views.render(view, value),
            None => Err(Thrown::unsupported(format!(
                "the view `{view}` without `app.setViewEngine()`, which did not run,"
            ))),
        }
    }
}

/// What a request's head leads to.
enum Begun {
    Answer(Outgoing),
    /// The route found, and `request.body`.
    Handle(Option<router::Matched>, Value),
    /// The route found, and the content type parser that wants the body.
    Read(Option<router::Matched>, body::Kind),
}

/// One request on its way through the application, the way Nest on Fastify handles it:
/// the router, the content type parser (where it stops for the body), then the route or
/// Nest's not-found handler.
pub(crate) struct Exchange<'a> {
    service: &'a Arc<Service>,
    request: &'a RequestHead,
    request_log: Option<Arc<dyn log::RequestLog>>,
    waiting: Option<(Option<router::Matched>, body::Kind)>,
}

impl<'a> Exchange<'a> {
    pub(crate) fn new(service: &'a Arc<Service>, request: &'a RequestHead) -> Exchange<'a> {
        Exchange {
            service,
            request,
            request_log: log::start_request(request),
            waiting: None,
        }
    }

    /// Runs up to the reply (and whether a route gave it), or to the parser that wants the
    /// body; `read` is what it gets.
    pub(crate) fn run(&mut self, read: Option<Read>) -> Result<(Dispatched, bool), Wanted> {
        let _scope = log::scope(self.request_log.clone());
        let begun = match (self.waiting.take(), read) {
            (Some((found, parser)), Some(read)) => {
                let body = match read {
                    Read::Whole(raw) => body::parse(parser, &raw),
                    Read::TooLarge => Err(body::too_large()),
                };
                match body {
                    Ok(body) => Begun::Handle(found, body),
                    Err(refused) => Begun::Answer(refuse_body(self.request, &refused)),
                }
            }
            _ => self.service.begin(self.request),
        };
        match begun {
            Begun::Answer(outgoing) => Ok((Dispatched::Ready(outgoing), false)),
            Begun::Handle(found, body) => {
                let request_log = self.request_log.clone();
                let routed = found.is_some();
                let dispatched = self.service.handle(self.request, request_log, found, body);
                Ok((dispatched, routed))
            }
            Begun::Read(found, parser) => {
                self.waiting = Some((found, parser));
                Err(Wanted {
                    limit: body::LIMIT as f64,
                    to_the_end: false,
                })
            }
        }
    }
}

/// The reply to a body a parser refuses.
fn refuse_body(request: &RequestHead, refused: &body::Refused) -> Outgoing {
    let headers = if refused.close {
        vec![("connection".to_owned(), "close".to_owned())]
    } else {
        Vec::new()
    };
    reply_thrown(request, &headers, &refused.thrown)
}

/// Nest's not-found handler.
fn not_found(request: &RequestHead) -> Outgoing {
    let message = format!("Cannot {} {}", request.method, request.original_url);
    reply_thrown(
        request,
        &[],
        &Thrown::builtin(404, "Not Found", &[Value::str(&message)]),
    )
}

/// `BaseExceptionFilter.catch(exception)` through `FastifyAdapter.reply()`: the filter's
/// log line and the reply, with the headers set before.
fn reply_thrown(request: &RequestHead, headers: &[(String, String)], thrown: &Thrown) -> Outgoing {
    let (status, body) = thrown.reply();
    // `reply.code()` throws for a status outside 100 to 599, and Fastify sends 1xx ones
    // as they are.
    let refused = (!(200..600).contains(&status))
        .then(|| Thrown::unsupported(format!("an exception with the status {status} on Fastify")));
    if let Some(refused) = refused {
        return reply_thrown(request, headers, &refused);
    }
    log_thrown(request, thrown);
    match reply::send(request, status, headers, &body) {
        Ok(outgoing) => outgoing,
        // The body does not serialize: Nest's filter answers that error.
        Err(thrown) => reply_thrown(request, headers, &thrown),
    }
}
