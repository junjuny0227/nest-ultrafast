//! Request dispatch without any I/O: body parsers, route lookup, handler, reply.

use std::sync::Arc;

use tokio::sync::oneshot;

use crate::{
    Route,
    body::{self, Check, Outcome},
    cors::{self, Cors},
    exception::Thrown,
    express::{self, APPLICATION_JSON, Outgoing, Payload, RequestHead, TEXT_HTML},
    js::{self, Value, json, promise::Settled},
    log::{self, Level},
    middleware::{Error, Flow, HeaderChange, Layer, Middleware, Response, status_text},
    path_pattern::PathPattern,
    payload::{Read, Unread, Wanted},
    realm,
    request::Request,
    response,
    router::Match,
};

/// Who answers a request no route matched.
pub(crate) enum NotFound {
    /// Nest's not-found handler, for every path.
    Nest,
    /// Under `app.setGlobalPrefix()`: Nest's handler is mounted under the prefix
    /// (`app.use(prefix, router)` with `router.all('*path')`) and on each excluded
    /// route's path (`app.all(path)`); any other path falls through to Express's
    /// `finalhandler`.
    Prefixed {
        prefix: PathPattern,
        /// The prefix as the application wrote it, when that is not `prefix`: where
        /// `@nestjs/platform-express` before 12.0.2 mounts the handler instead.
        written: Option<PathPattern>,
        excluded: Vec<PathPattern>,
    },
}

/// What Express runs before Nest's router, in the order it was mounted: what the
/// application mounted while it started (`app.enableCors()`, `app.use(json())`,
/// `app.useBodyParser()`, `app.useStaticAssets()`), then what `init()` mounts (the
/// `cors` option, Nest's default body parsers).
pub enum Stage {
    Cors(Cors),
    /// A body parser, under `mounts` (`app.use(path, parser)`; `None`: every path).
    Parser {
        parser: body::Parser,
        mounts: Option<Vec<String>>,
    },
    /// Another Express layer (`express.static()`).
    Layer(Box<dyn Layer>),
    /// `app.use([path, ]fn)`: a function of the application, helmet or cookie-parser,
    /// under `mounts` (`None`: every path).
    Use {
        middleware: Middleware,
        mounts: Option<Vec<String>>,
    },
}

/// `vary(res, field)` of vary 1.1.2 (`append()`): the `Vary` value with `field` added
/// unless it is listed already (`*` absorbs everything).
fn vary_append(header: &str, field: &str) -> String {
    let parse = |text: &str| -> Vec<String> {
        text.split(',')
            .map(|part| part.trim_matches(' ').to_owned())
            .filter(|part| !part.is_empty())
            .collect()
    };
    let fields = parse(field);
    let mut vals = parse(&header.to_lowercase());
    if fields.iter().any(|f| f == "*") || vals.iter().any(|v| v == "*") {
        return "*".to_owned();
    }
    let mut val = header.to_owned();
    for field in fields {
        let lower = field.to_lowercase();
        if !vals.contains(&lower) {
            vals.push(lower);
            val = if val.is_empty() {
                field
            } else {
                format!("{val}, {field}")
            };
        }
    }
    val
}

/// Headers of the `cors` middleware on the response the application's middleware
/// changes: each `res.setHeader()`, and `Vary` through `vary()`.
fn set_headers(express: &Request, headers: Vec<(String, String)>) {
    let mut out = express.out();
    for (name, value) in headers {
        let value = match out.get(&name) {
            Some(old) if name.eq_ignore_ascii_case("vary") => vary_append(&old.join(", "), &value),
            _ => value,
        };
        out.set(&name, vec![value]);
    }
    express.keep(out);
}

/// helmet's `res.setHeader()`/`res.removeHeader()` calls.
fn change_headers(express: &Request, changes: &[HeaderChange]) {
    let mut out = express.out();
    for change in changes {
        match change {
            HeaderChange::Set(name, value) => out.set(name, vec![value.clone()]),
            HeaderChange::Remove(name) => out.remove(name),
        }
    }
    express.keep(out);
}

/// `ExpressAdapter.reply(response, body, status)` of Nest's exception filter when the
/// response has a `Content-Type` before it (set by a layer, in `preset`, or by the
/// application's middleware): `None` when there is none, or when the reply replaces it
/// with `application/json`, with Nest's warning (`response::content_type_mismatch`, as
/// the installed `@nestjs/platform-express` decides); else the type `res.json()` sends,
/// the one set with its charset reflected (`application/problem+json; charset=utf-8`).
fn preset_content_type(
    preset: &[(String, String)],
    body: &Value,
    status: u16,
) -> Result<Option<String>, Thrown> {
    let base = crate::settings::init_headers();
    let Some((_, content_type)) = preset
        .iter()
        .chain(base.iter())
        .find(|(name, _)| name.eq_ignore_ascii_case("content-type"))
    else {
        return Ok(None);
    };
    if response::content_type_mismatch(content_type, body, Some(status))? {
        response::warn_content_type();
        return Ok(None);
    }
    match response::reflect_charset(content_type) {
        Ok(kept) => Ok(Some(kept)),
        // `res.json()` throws inside the exception filter, past it.
        Err(_) => Err(Thrown::unsupported(format!(
            "Nest's error reply after a `Content-Type` that `res.json()` rejects (`{content_type}`)"
        ))),
    }
}

/// The stages of an application whose bootstrap mounts nothing itself: the `cors`
/// option or `app.enableCors()`, then Nest's default body parsers.
pub fn default_stages(cors: Option<Cors>) -> Vec<Stage> {
    let mut stages: Vec<Stage> = cors.into_iter().map(Stage::Cors).collect();
    for kind in [body::Kind::Json, body::Kind::Urlencoded] {
        stages.push(Stage::Parser {
            parser: body::Parser::new(kind, false),
            mounts: None,
        });
    }
    stages
}

/// Whether Express's router runs a layer mounted at one of `mounts` for `path`: a
/// mount matches (case-insensitively, without its trailing slashes) the start of the
/// path, up to a `/` or the end.
fn mounted(mounts: &[String], path: &str) -> bool {
    mounts.iter().any(|mount| {
        let mount = mount.trim_end_matches('/');
        path.get(..mount.len())
            .is_some_and(|head| head.eq_ignore_ascii_case(mount))
            && (path.len() == mount.len() || path[mount.len()..].starts_with('/'))
    })
}

/// The reply to a request: ready, or still waiting for a timer (the handler's promise
/// settles in a later event-loop callback, which sends the reply).
pub(crate) enum Dispatched {
    Ready(Outgoing),
    Pending(oneshot::Receiver<Outgoing>),
    /// An `@Sse()` route (M20): its head once Nest writes it, with the event stream.
    Stream(oneshot::Receiver<crate::sse::Streamed>),
}

/// The reply to a request whose body is there, waiting for a pending one on this thread
/// (outside a tokio runtime).
#[cfg(test)]
pub(crate) fn dispatch(
    routes: &[Route],
    layers: &[Box<dyn Layer>],
    not_found: &NotFound,
    request: &RequestHead,
    body: &[u8],
) -> Outgoing {
    let stages = default_stages(None);
    let service = Service {
        routes,
        layers,
        not_found,
        stages: &stages,
    };
    let mut exchange = Exchange::new(service, request, None);
    let mut read = None;
    let dispatched = loop {
        match exchange.run(read.take()) {
            Step::Answer { dispatched, .. } => break dispatched,
            Step::Read(_) => read = Some(Read::Whole(bytes::Bytes::copy_from_slice(body))),
        }
    };
    match dispatched {
        Dispatched::Ready(outgoing) => outgoing,
        Dispatched::Pending(reply) => reply.blocking_recv().expect("a pending reply is sent"),
        Dispatched::Stream(reply) => {
            reply
                .blocking_recv()
                .expect("an event stream's head is sent")
                .outgoing
        }
    }
}

/// The application's side of a request on Express: the `stages` (CORS, body parsers,
/// static files), the routes, the middleware that modules registered at `onModuleInit`
/// (`layers`), then Nest's not-found handler, or its error handler for an error passed
/// down the stack.
#[derive(Clone, Copy)]
pub(crate) struct Service<'a> {
    pub(crate) routes: &'a [Route],
    pub(crate) layers: &'a [Box<dyn Layer>],
    pub(crate) not_found: &'a NotFound,
    pub(crate) stages: &'a [Stage],
}

/// How far an [`Exchange`] came.
pub(crate) enum Step {
    /// A body parser wants the body: [`Exchange::run`] goes on with what it gets.
    Read(Wanted),
    /// The reply, and the headers the `cors` middleware set, which every reply carries;
    /// whether a route gave it, which Nest does in a later microtask, or Express at once.
    Answer {
        dispatched: Dispatched,
        set_by_cors: Vec<(String, String)>,
        routed: bool,
    },
}

/// One request on its way through a [`Service`]. It stops where a body parser needs the
/// body, so that whatever answers before, or without it, does so from the head.
pub(crate) struct Exchange<'a> {
    service: Service<'a>,
    request: &'a RequestHead,
    /// The body nobody read yet, for a route's multer.
    unread: Option<Unread>,
    /// What the logger adds to the lines written while this request runs.
    request_log: Option<Arc<dyn log::RequestLog>>,
    /// The stage it stopped at.
    stage: usize,
    /// What the parser it stopped at passes on when it gets no body.
    refusal: Option<Thrown>,
    pending: Option<Error>,
    set_by_cors: Vec<(String, String)>,
    /// `req.body` (`undefined` until a parser reads the body), and whether one did
    /// (body-parser then skips: the stream is finished).
    body: Value,
    raw_body: Option<Vec<u8>>,
    consumed: bool,
    response: Response,
    /// The request as the application's middleware sees it, once one runs; from then on
    /// every reply starts from the headers they left on its response.
    express: Option<Arc<Request>>,
}

impl<'a> Exchange<'a> {
    pub(crate) fn new(
        service: Service<'a>,
        request: &'a RequestHead,
        unread: Option<Unread>,
    ) -> Exchange<'a> {
        Exchange {
            service,
            request,
            unread,
            request_log: log::start_request(request),
            stage: 0,
            refusal: None,
            pending: None,
            set_by_cors: Vec::new(),
            body: Value::Undefined,
            raw_body: None,
            consumed: false,
            response: Response::default(),
            express: None,
        }
    }

    /// Runs up to the reply, or to the next parser that wants the body; `read` is what
    /// the last one gets.
    pub(crate) fn run(&mut self, read: Option<Read>) -> Step {
        let _scope = log::scope(self.request_log.clone());
        let _base = self
            .express
            .clone()
            .map(|express| crate::settings::base_scope(Some(express)));
        if let Some(read) = read {
            self.parsed(read);
        }
        let mut routed = false;
        let dispatched = match self.stages() {
            Err(wanted) => return Step::Read(wanted),
            Ok(Some(outgoing)) => Dispatched::Ready(outgoing),
            Ok(None) => {
                let _base = self
                    .express
                    .clone()
                    .map(|express| crate::settings::base_scope(Some(express)));
                self.route(&mut routed)
            }
        };
        Step::Answer {
            dispatched,
            set_by_cors: std::mem::take(&mut self.set_by_cors),
            routed,
        }
    }

    /// The parser this stopped at goes on.
    fn parsed(&mut self, read: Read) {
        let Stage::Parser { parser, .. } = &self.service.stages[self.stage] else {
            unreachable!("only a parser waits for the body");
        };
        let outcome = match (read, self.refusal.take()) {
            (Read::Whole(bytes), None) => parser.parse(self.request, &bytes),
            (_, refusal) => Outcome::Failed(refusal.unwrap_or_else(body::too_large)),
        };
        self.consumed = true;
        match outcome {
            Outcome::Skipped => {}
            Outcome::Parsed { body, raw } => {
                self.body = body;
                self.raw_body = raw;
                if let Some(express) = &self.express {
                    express.parsed(&self.body, self.raw_body.as_ref());
                }
            }
            Outcome::Failed(thrown) => self.pending = Some(parser_error(thrown)),
        }
        self.stage += 1;
    }

    /// The stages from the one this stopped at: a reply of one of them, or `None` for the
    /// routes to go on; `Err` where a parser wants the body.
    fn stages(&mut self) -> Result<Option<Outgoing>, Wanted> {
        let request = self.request;
        let path = request.path();
        let mut _base = None;
        while let Some(stage) = self.service.stages.get(self.stage) {
            match stage {
                Stage::Cors(cors) if self.pending.is_none() => match cors.apply(request) {
                    cors::Applied::Answered(mut outgoing) => {
                        // After the application's middleware: the preflight's headers are
                        // set on the response they changed (`Vary` through `vary()`).
                        if let Some(express) = &self.express {
                            let base = crate::settings::init_headers().len();
                            let added =
                                outgoing.headers.split_off(base.min(outgoing.headers.len()));
                            set_headers(express, added);
                            outgoing.headers = express.out().lines();
                        }
                        cors::merge(std::mem::take(&mut self.set_by_cors), &mut outgoing);
                        return Ok(Some(outgoing));
                    }
                    cors::Applied::Next(headers) => match &self.express {
                        Some(express) => set_headers(express, headers),
                        None => self.set_by_cors.extend(headers),
                    },
                },
                Stage::Use { middleware, mounts } => {
                    // Express runs ordinary middleware without an error pending and error
                    // middleware (four parameters) only with one.
                    let handles_errors = matches!(middleware, Middleware::App { params: 4, .. });
                    if self.pending.is_some() != handles_errors
                        || mounts.as_ref().is_some_and(|mounts| !mounted(mounts, path))
                    {
                        self.stage += 1;
                        continue;
                    }
                    let express = self.express.get_or_insert_with(|| {
                        let created = Arc::new(Request::express(
                            request.clone(),
                            self.body.clone(),
                            self.raw_body.clone(),
                        ));
                        set_headers(&created, std::mem::take(&mut self.set_by_cors));
                        created
                    });
                    if _base.is_none() {
                        _base = Some(crate::settings::base_scope(Some(Arc::clone(express))));
                    }
                    let flow = match middleware {
                        Middleware::Headers(changes) => {
                            change_headers(express, changes);
                            Flow::Next
                        }
                        Middleware::Cookies(parser) => {
                            let _realm = realm::enter();
                            match parser.run(&express.js_object()) {
                                Ok(()) => Flow::Next,
                                Err(thrown) => Flow::Error(Error::Thrown(thrown)),
                            }
                        }
                        Middleware::App { function, params } => crate::boot::run_middleware(
                            express,
                            function,
                            *params,
                            mounts.as_deref(),
                            self.pending.take(),
                        ),
                    };
                    match flow {
                        Flow::Next => {}
                        Flow::Error(error) => self.pending = Some(error),
                        Flow::Done(outgoing) => return Ok(Some(outgoing)),
                    }
                }
                Stage::Parser { parser, mounts } if self.pending.is_none() && !self.consumed => {
                    if mounts.as_ref().is_none_or(|mounts| mounted(mounts, path)) {
                        match parser.check(request) {
                            Check::Skip => {}
                            Check::Fail(thrown) => {
                                self.consumed = true;
                                self.pending = Some(parser_error(thrown));
                            }
                            Check::FailAfter(thrown) => {
                                self.refusal = Some(thrown);
                                return Err(Wanted {
                                    limit: -1.0,
                                    to_the_end: true,
                                });
                            }
                            Check::Read { limit } => {
                                return Err(Wanted {
                                    limit,
                                    to_the_end: true,
                                });
                            }
                        }
                    }
                }
                Stage::Layer(layer) => {
                    let flow = match self.pending.take() {
                        None => layer.handle(request, &mut self.response),
                        Some(error) => layer.handle_error(error, request, &mut self.response),
                    };
                    match flow {
                        Flow::Next => {}
                        Flow::Error(error) => self.pending = Some(error),
                        Flow::Done(mut outgoing) => {
                            cors::merge(std::mem::take(&mut self.set_by_cors), &mut outgoing);
                            return Ok(Some(outgoing));
                        }
                    }
                }
                _ => {}
            }
            self.stage += 1;
        }
        Ok(None)
    }

    /// The routes, then what comes after them.
    fn route(&mut self, routed: &mut bool) -> Dispatched {
        let Service {
            routes,
            layers,
            not_found,
            stages,
        } = self.service;
        let request = self.request;
        let request_log = self.request_log.clone();
        let express = self.express.clone();
        let consumed = self.consumed;
        let mut pending = self.pending.take();
        let mut response = std::mem::take(&mut self.response);
        let path = request.path();
        // Express skips the routes while an error is pending.
        for route in routes.iter().filter(|_| pending.is_none()) {
            // Express matches (and decodes) a route's path before it looks at the method.
            let params = match route.pattern.matches(path) {
                Match::No => continue,
                Match::BadParam(raw) => {
                    // `next(err)`: no later route matches with an error pending.
                    pending = Some(Error::bad_param(&raw));
                    break;
                }
                Match::Yes(params) => params,
            };
            if !route.method.handles(&request.method) {
                continue;
            }
            let input = Arc::new(
                Request::new(
                    request.clone(),
                    params,
                    std::mem::replace(&mut self.body, Value::Undefined),
                )
                .with_raw_body(self.raw_body.take())
                .with_unread((!consumed).then(|| self.unread.clone()))
                .with_route(route.status, &route.headers)
                .adopt(express.as_deref()),
            );
            input.know_self();
            *routed = true;
            // From the guards to `res.json`, and through every microtask the handler
            // causes, Node runs the request without another request's code in between.
            let _realm = realm::enter();
            let outcome = (route.handler)(&input);
            js::run_microtasks();
            if route.response == response::Mode::Sse {
                // `RouterResponseController.sse()` once the handler's promise settles.
                let (send, receive) = oneshot::channel();
                let (head, status, route_headers) =
                    (request.clone(), route.status, route.headers.clone());
                let (scope, base) = (request_log.clone(), express.clone());
                if let Some(request_log) = &request_log {
                    request_log.routed(&request.method, &route.path);
                }
                let begin = move |settled: Settled| {
                    let _scope = log::scope(scope);
                    let _base = crate::settings::base_scope(base.clone());
                    crate::sse::start(head, input, status, route_headers, base, settled, send);
                };
                match outcome {
                    Ok(Value::Promise(promise)) => match promise.result() {
                        Some(settled) => begin(settled),
                        None => promise.then(begin),
                    },
                    other => begin(other),
                }
                js::run_microtasks();
                return Dispatched::Stream(receive);
            }
            // Nest sets the status and the `@Header()` headers after the guards and
            // before the interceptors and pipes run, so they stay on an error reply from
            // a pipe or the handler (which only changes the status), not on one from a
            // guard. Headers set while the pipeline ran stay on any reply.
            let answer = {
                let (request, status, route_headers) =
                    (request.clone(), route.status, route.headers.clone());
                let (request_log, path, mode) =
                    (request_log.clone(), route.path.clone(), route.response);
                let express = express.clone();
                let view = route.render.clone();
                let layered = !layers.is_empty();
                move |settled: Settled| {
                    let _scope = log::scope(request_log.clone());
                    let _base = crate::settings::base_scope(express.clone());
                    let (request, settled) = match input.changed_head() {
                        Ok(changed) => (changed.unwrap_or(request), settled),
                        Err(thrown) => (request, Err(thrown)),
                    };
                    let outgoing = if mode == response::Mode::Nest {
                        let headers = input.reply_headers(&route_headers);
                        // `ExpressAdapter.reply()` keeps a `Content-Type` set before, which
                        // this reply does not model.
                        let preset = express
                            .as_ref()
                            .is_some_and(|express| express.out().get("Content-Type").is_some());
                        match settled {
                        Ok(_) if preset => reply_thrown(
                            &request,
                            &headers,
                            &Thrown::unsupported(
                                "a route's reply after the application's middleware set `Content-Type`"
                                    .to_owned(),
                            ),
                        ),
                        Ok(value) => match &view {
                            None => reply(&request, status, &headers, &value, None),
                            Some(view) => match render(view, &value, layered) {
                                Ok(html) => {
                                    reply(&request, status, &headers, &Value::String(html), None)
                                }
                                Err(thrown) => reply_thrown(&request, &headers, &thrown),
                            },
                        },
                        Err(thrown) => reply_thrown(&request, &headers, &thrown),
                    }
                    } else {
                        response::finish(&request, &input, mode, settled)
                    };
                    if let Some(request_log) = &request_log {
                        request_log.routed(&request.method, &path);
                    }
                    outgoing
                }
            };
            // `await` of what the handler returned (Nest awaits a promise).
            let dispatched = match outcome {
                Ok(Value::Promise(promise)) => match promise.result() {
                    Some(settled) => Dispatched::Ready(answer(settled)),
                    // Waiting for a timer or for I/O (a database query): its callback
                    // settles the promise, and the reply goes out from that callback's
                    // microtasks, as `res.json` does in Node. Other requests run in the
                    // meantime.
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
            };
            return dispatched;
        }

        for layer in layers {
            let flow = match pending.take() {
                None => layer.handle(request, &mut response),
                Some(error) => layer.handle_error(error, request, &mut response),
            };
            match flow {
                Flow::Next => {}
                Flow::Error(error) => pending = Some(error),
                Flow::Done(outgoing) => return Dispatched::Ready(outgoing),
            }
        }
        if let Some(error) = pending {
            return Dispatched::Ready(nest_error_handler(request, &response, error));
        }

        if let NotFound::Prefixed {
            prefix,
            written,
            excluded,
        } = not_found
            && !nest_answers_not_found(prefix, written.as_ref(), excluded, path)
        {
            // Router 2 answers an `OPTIONS` request its stack left unanswered with the
            // methods of the routes whose path matched (`setup()`'s, outside the prefix).
            if request.method == "OPTIONS" {
                let allowed: Vec<&str> = stages
                    .iter()
                    .filter_map(|stage| match stage {
                        Stage::Layer(layer) => Some(layer.allows(request)),
                        _ => None,
                    })
                    .flatten()
                    .copied()
                    .collect();
                if !allowed.is_empty() {
                    return Dispatched::Ready(
                        crate::packages::serve_static::swagger::options_response(&allowed),
                    );
                }
            }
            return Dispatched::Ready(express::final_handler_not_found(request));
        }
        // Nest registers a final handler that throws
        // `new NotFoundException(`Cannot ${method} ${originalUrl}`)`.
        let message = format!("Cannot {} {}", request.method, request.original_url);
        let reply = reply_thrown(
            request,
            &[],
            &Thrown::builtin(404, "Not Found", &[Value::str(&message)]),
        );
        Dispatched::Ready(reply)
    }
}

/// `res.render(view, data)`. Its errors go to `next()`, not to the route's exception
/// filter: through what modules mounted after the routes (`layered`), of which
/// `ServeStaticModule`'s error middleware answers a 404 for a text with `ENOENT`.
fn render(view: &str, data: &Value, layered: bool) -> Result<js::JsString, Thrown> {
    crate::views::render(view, data).map_err(|thrown| match &thrown {
        Thrown::Error(error) if layered && error.text().contains("ENOENT") => {
            Thrown::unsupported(format!(
                "a missing layout of the view `{view}` in an application with `ServeStaticModule`"
            ))
        }
        _ => thrown,
    })
}

/// Whether Nest's not-found handler is mounted where Express looks for `path` under
/// `app.setGlobalPrefix()`, as the installed `@nestjs/platform-express` mounts it:
/// - before 12.0.2 at the prefix as written (`app.use('api', ...)` never matches), from
///   12.0.2 at the normalized prefix;
/// - from 12.1.3 (with `@nestjs/core` 12.1.3, which passes the list) also on each
///   excluded route's path; before, nowhere there.
fn nest_answers_not_found(
    prefix: &PathPattern,
    written: Option<&PathPattern>,
    excluded: &[PathPattern],
    path: &str,
) -> bool {
    let releases = crate::releases::get();
    let mount = match written {
        Some(written) if !releases.prefix_not_found => written,
        _ => prefix,
    };
    mount.matches_start(path)
        || (releases.excluded_not_found && excluded.iter().any(|route| route.matches(path)))
}

/// A body parser's error as `next(err)` passes it: Nest maps it to `thrown`.
fn parser_error(thrown: Thrown) -> Error {
    match &thrown {
        Thrown::Http { body, .. } => {
            let message = match js::get(body, "message") {
                Ok(Value::String(message)) => message.to_string_lossy(),
                _ => String::new(),
            };
            Error::Mapped { message, thrown }
        }
        _ => Error::Thrown(thrown),
    }
}

/// Nest's error handler (`registerExceptionHandler`, mounted at the root): the error
/// goes through `ExpressAdapter.mapException`, then `BaseExceptionFilter`, whose reply
/// keeps the headers earlier middleware set (`send`'s `ETag`, `Content-Range`, ...).
fn nest_error_handler(request: &RequestHead, response: &Response, error: Error) -> Outgoing {
    let thrown = match error {
        Error::Thrown(thrown) | Error::Mapped { thrown, .. } => thrown,
        // `new HttpException(message, status)`; an error that must not reach the
        // client only gets the status text.
        Error::Http(error) if error.status < 500 => {
            let message = if error.expose {
                error.message.clone()
            } else {
                status_text(error.status)
                    .unwrap_or("Internal server error")
                    .to_owned()
            };
            Thrown::http_error(error.status, &message)
        }
        // A server fault stays unmapped: `handleUnknownError` answers its status and
        // status text, and logs it.
        Error::Http(error) => {
            log::nest_exception(&error.message);
            let message = if error.expose {
                error.message.as_str()
            } else {
                status_text(error.status).unwrap_or("Internal server error")
            };
            let body = Value::object(vec![
                ("statusCode", Value::Number(f64::from(error.status))),
                ("message", Value::str(message)),
            ]);
            Thrown::Http {
                status: error.status,
                response: body.clone(),
                body,
                class: "HttpException",
                options: Value::Undefined,
            }
        }
    };
    // `ExpressAdapter.reply` replaces a Content-Type that is not JSON, with a warning.
    reply_thrown(request, &response.headers, &thrown)
}

/// `ExpressAdapter.reply(response, body, status)`; `content_type` is a type set before
/// the reply that it keeps ([`preset_content_type`]).
fn reply(
    request: &RequestHead,
    status: u16,
    headers: &[(String, String)],
    value: &Value,
    content_type: Option<String>,
) -> Outgoing {
    let payload = match value {
        Value::Undefined | Value::Null => None,
        // `isObject(body) ? response.json(body) : response.send(String(body))`
        Value::Object(_) if js::function::is_function(value) => match js::string(value) {
            Ok(text) => return reply(request, status, headers, &text, content_type),
            Err(error) => return reply_thrown(request, headers, &Thrown::from(error)),
        },
        Value::Array(_) | Value::Object(_) => match json::stringify(value) {
            Ok(body) => Some(Payload {
                content_type: content_type.map_or(APPLICATION_JSON.into(), Into::into),
                body: body.expect("objects always serialize").to_utf8(),
            }),
            // `res.json()` throws (a value that contains itself); the exception filter
            // answers instead.
            Err(error) => return reply_thrown(request, headers, &Thrown::from(error)),
        },
        primitive => Some(Payload {
            content_type: content_type.map_or(TEXT_HTML.into(), Into::into),
            body: primitive
                .to_js_string()
                .expect("primitives always convert to strings")
                .to_utf8(),
        }),
    };
    express::send(request, status, headers, payload)
}

/// `BaseExceptionFilter.catch(exception)`: the reply (whose warning about a
/// `Content-Type` set before comes first), then the filter's log line.
pub(crate) fn reply_thrown(
    request: &RequestHead,
    headers: &[(String, String)],
    thrown: &Thrown,
) -> Outgoing {
    let (status, body) = thrown.reply();
    // A refusal answers as nest-ultrafast's own 500, whatever was set before.
    let preset = match thrown {
        Thrown::Unsupported(_) => Ok(None),
        _ => preset_content_type(headers, &body, status),
    };
    match preset {
        Ok(content_type) => {
            log_thrown(request, thrown);
            reply(request, status, headers, &body, content_type)
        }
        Err(refused) => reply_thrown(request, headers, &refused),
    }
}

/// What `BaseExceptionFilter` logs about `thrown`.
pub(crate) fn log_thrown(request: &RequestHead, thrown: &Thrown) {
    match thrown {
        Thrown::Http { .. } => {}
        Thrown::Error(error) => match error.unprintable() {
            None if error.has_shown() => log::nest_exception(
                &js::inspect::inspect_logged(&crate::exception::caught(thrown.clone()))
                    .to_string_lossy(),
            ),
            None => log::nest_exception(error.text()),
            // Nest's entry would list the error's own properties, which are not
            // reproduced (TypeORM's `QueryFailedError`).
            Some(why) => eprintln!(
                "nest-ultrafast: answered {} {} with Nest's 500; Nest's `ExceptionsHandler` entry for `{}` is not reproduced: {why}",
                request.method,
                request.original_url,
                error.text()
            ),
        },
        // `logger.error(exception)` of a string prints the string.
        Thrown::String(text) => {
            log::nest(Level::Error, "ExceptionsHandler", &text.to_string_lossy());
        }
        Thrown::Unsupported(what) => {
            eprintln!(
                "nest-ultrafast: answered {} {} with a 500: nest-ultrafast does not support {what} yet",
                request.method, request.original_url
            );
        }
        // Only bootstrap code ends the process, before a request is answered.
        Thrown::Exit(_) => {}
    }
}

#[cfg(test)]
mod tests {
    use super::{NotFound, dispatch};
    use crate::{
        Method, Outcome, Route, Thrown,
        express::RequestHead,
        js::{self, Value},
        pipes,
    };

    fn routes() -> Vec<Route> {
        vec![
            Route::new(Method::Get, "/", 200, |_| Ok(Value::str("Hello World!"))),
            Route::new(Method::Post, "/items", 201, |_| Ok(Value::str("created"))),
            Route::new(Method::Get, "/cats", 200, |_| {
                Ok(Value::array(vec![Value::str("Tom")]))
            }),
            Route::new(Method::Get, "/cats/:id", 200, |req| {
                pipes::parse_int(req.param("id"), pipes::Options::DEFAULT)
            })
            .header("X-Trace", "on"),
        ]
    }

    fn request(method: &str, url: &str) -> RequestHead {
        RequestHead {
            method: method.into(),
            original_url: url.into(),
            headers: Vec::new(),
            remote_address: None,
            absolute: None,
        }
    }

    fn body(out: &crate::express::Outgoing) -> &str {
        std::str::from_utf8(&out.body).unwrap()
    }

    #[test]
    fn routes_by_method_and_path_ignoring_query() {
        let out = dispatch(
            &routes(),
            &[],
            &NotFound::Nest,
            &request("GET", "/?x=1"),
            b"",
        );
        assert_eq!((out.status, body(&out)), (200, "Hello World!"));
        assert_eq!(
            dispatch(
                &routes(),
                &[],
                &NotFound::Nest,
                &request("POST", "/items"),
                b""
            )
            .status,
            201
        );
        assert_eq!(
            dispatch(
                &routes(),
                &[],
                &NotFound::Nest,
                &request("GET", "/cats"),
                b""
            )
            .header("content-type"),
            Some("application/json; charset=utf-8")
        );
    }

    #[test]
    fn head_uses_the_get_route() {
        let out = dispatch(&routes(), &[], &NotFound::Nest, &request("HEAD", "/"), b"");
        assert_eq!(out.status, 200);
        assert!(out.body.is_empty());
    }

    #[test]
    fn unmatched_is_nest_not_found_with_original_url() {
        let out = dispatch(
            &routes(),
            &[],
            &NotFound::Nest,
            &request("POST", "/?x=1"),
            b"",
        );
        assert_eq!(out.status, 404);
        assert_eq!(
            body(&out),
            r#"{"message":"Cannot POST /?x=1","error":"Not Found","statusCode":404}"#
        );
    }

    /// R1 and R2: who answers an unmatched request under `setGlobalPrefix('api', {
    /// exclude: ['health'] })` (written without a leading slash), per release.
    #[test]
    fn prefix_not_found_follows_the_installed_release() {
        use crate::releases::{self, Releases};
        let not_found = crate::app::App::new(crate::app::Port::fixed(0))
            .global_prefix_written("api/", "/api", &["/health"])
            .not_found;
        let answer = |record: Releases, method: &str, url: &str| {
            releases::with(record, || {
                let out = dispatch(&routes(), &[], &not_found, &request(method, url), b"");
                let kind = if body(&out).starts_with("<!DOCTYPE html>") {
                    "express"
                } else {
                    "nest"
                };
                (out.status, kind)
            })
        };
        let latest = Releases::LATEST;
        let before_1213 = Releases {
            excluded_not_found: false,
            ..latest
        };
        let before_1202 = Releases {
            prefix_not_found: false,
            ..before_1213
        };
        for (url, method) in [("/api/nope", "GET"), ("/api", "GET"), ("/API/x/", "POST")] {
            assert_eq!(answer(latest, method, url), (404, "nest"), "{url}");
            assert_eq!(answer(before_1213, method, url), (404, "nest"), "{url}");
            assert_eq!(answer(before_1202, method, url), (404, "express"), "{url}");
        }
        assert_eq!(answer(latest, "DELETE", "/health"), (404, "nest"));
        assert_eq!(answer(before_1213, "DELETE", "/health"), (404, "express"));
        assert_eq!(answer(before_1202, "DELETE", "/health"), (404, "express"));
        for record in [latest, before_1213, before_1202] {
            assert_eq!(answer(record, "GET", "/nope"), (404, "express"));
            assert_eq!(answer(record, "GET", "/"), (200, "nest"));
        }
        // A prefix written with a leading slash is mounted the same way by every release.
        let slashed = crate::app::App::new(crate::app::Port::fixed(0))
            .global_prefix_written("/api/", "/api", &[])
            .not_found;
        let out = releases::with(before_1202, || {
            dispatch(&routes(), &[], &slashed, &request("GET", "/api/nope"), b"")
        });
        assert_eq!(
            body(&out),
            r#"{"message":"Cannot GET /api/nope","error":"Not Found","statusCode":404}"#
        );
    }

    #[test]
    fn pipe_errors_keep_route_headers() {
        let out = dispatch(
            &routes(),
            &[],
            &NotFound::Nest,
            &request("GET", "/cats/x"),
            b"",
        );
        assert_eq!(out.status, 400);
        assert_eq!(out.header("x-trace"), Some("on"));
        let out = dispatch(
            &routes(),
            &[],
            &NotFound::Nest,
            &request("GET", "/cats/7"),
            b"",
        );
        assert_eq!((out.status, body(&out)), (200, "7"));
    }

    #[test]
    fn handlers_run_one_at_a_time_like_node() {
        // A read-modify-write that yields in the middle: without the realm lock,
        // concurrent requests would lose updates that Node never loses.
        let counter = std::sync::Arc::new(crate::js::Shared::new(Value::Number(0.0)));
        let field = std::sync::Arc::clone(&counter);
        let routes = std::sync::Arc::new(vec![Route::new(Method::Post, "/inc", 201, move |_| {
            let old = field.borrow().clone();
            std::thread::yield_now();
            let new = crate::js::add(&old, &Value::Number(1.0))?;
            *field.borrow() = new.clone();
            Ok(new)
        })]);
        let threads: Vec<_> = (0..8)
            .map(|_| {
                let routes = std::sync::Arc::clone(&routes);
                std::thread::spawn(move || {
                    for _ in 0..500 {
                        assert_eq!(
                            dispatch(&routes, &[], &NotFound::Nest, &request("POST", "/inc"), b"")
                                .status,
                            201
                        );
                    }
                })
            })
            .collect();
        for thread in threads {
            thread.join().unwrap();
        }
        assert!(counter.borrow().strict_equals(&Value::Number(4000.0)));
    }

    /// `async inc() { const old = this.n; await null; await null; this.n = old + 1; return old; }`
    fn async_increment(counter: &std::sync::Arc<crate::js::Shared<Value>>) -> Outcome {
        let field = std::sync::Arc::clone(counter);
        Ok(js::async_fn(async move {
            let old = field.borrow().clone();
            js::await_value(Value::Null).await?;
            std::thread::yield_now();
            js::await_value(Value::Null).await?;
            *field.borrow() = js::add(&old, &Value::Number(1.0))?;
            Ok(old)
        }))
    }

    #[test]
    fn requests_do_not_interleave_at_awaits_like_node() {
        // Node runs a request's handler and all the microtasks it queues in one
        // event-loop callback, so another connection's request never runs between two
        // `await`s of settled promises: no update is lost (docs/architecture.md).
        let counter = std::sync::Arc::new(crate::js::Shared::new(Value::Number(0.0)));
        let field = std::sync::Arc::clone(&counter);
        let routes = std::sync::Arc::new(vec![Route::new(Method::Post, "/inc", 201, move |_| {
            async_increment(&field)
        })]);
        let threads: Vec<_> = (0..8)
            .map(|_| {
                let routes = std::sync::Arc::clone(&routes);
                std::thread::spawn(move || {
                    for _ in 0..300 {
                        assert_eq!(
                            dispatch(&routes, &[], &NotFound::Nest, &request("POST", "/inc"), b"")
                                .status,
                            201
                        );
                    }
                })
            })
            .collect();
        for thread in threads {
            thread.join().unwrap();
        }
        assert!(counter.borrow().strict_equals(&Value::Number(2400.0)));
    }

    #[test]
    fn a_promise_is_awaited_and_a_rejection_is_an_exception_reply() {
        let routes = vec![
            Route::new(Method::Get, "/ok", 200, |_| {
                Ok(js::async_fn(async {
                    let v = js::await_value(js::promise_resolve(Value::str("done"))).await?;
                    Ok(v)
                }))
            }),
            Route::new(Method::Get, "/gone", 200, |_| {
                Ok(js::async_fn(async {
                    js::await_value(Value::Null).await?;
                    Err(Thrown::builtin(404, "Not Found", &[Value::str("gone")]))
                }))
            })
            .header("X-Trace", "on"),
        ];
        let out = dispatch(&routes, &[], &NotFound::Nest, &request("GET", "/ok"), b"");
        assert_eq!((out.status, body(&out)), (200, "done"));
        let out = dispatch(&routes, &[], &NotFound::Nest, &request("GET", "/gone"), b"");
        assert_eq!(out.status, 404);
        assert_eq!(out.header("x-trace"), Some("on"));
        assert_eq!(
            body(&out),
            r#"{"message":"gone","error":"Not Found","statusCode":404}"#
        );
    }

    #[test]
    fn a_handler_waiting_for_a_timer_lets_other_requests_run() {
        // `async wait() { await new Promise((r) => setTimeout(r, 1000)); return this.n; }`
        // and `bump() { return ++this.n; }`: while `wait` waits, `bump` runs, as on
        // Node's event loop, and `wait` then reads what `bump` wrote. (The timer is long
        // enough for `bump` to come first on a loaded machine too.)
        let counter = std::sync::Arc::new(crate::js::Shared::new(Value::Number(0.0)));
        let (read, write) = (
            std::sync::Arc::clone(&counter),
            std::sync::Arc::clone(&counter),
        );
        let routes = std::sync::Arc::new(vec![
            Route::new(Method::Get, "/wait", 200, move |_| {
                let field = std::sync::Arc::clone(&read);
                Ok(js::async_fn(async move {
                    js::await_value(js::timers::delay(&Value::Number(1000.0))?).await?;
                    Ok(field.borrow().clone())
                }))
            })
            .header("X-Trace", "on"),
            Route::new(Method::Post, "/bump", 201, move |_| {
                let new = crate::js::add(&write.borrow().clone(), &Value::Number(1.0))?;
                *write.borrow() = new.clone();
                Ok(new)
            }),
        ]);
        let waiting = {
            let routes = std::sync::Arc::clone(&routes);
            std::thread::spawn(move || {
                dispatch(&routes, &[], &NotFound::Nest, &request("GET", "/wait"), b"")
            })
        };
        std::thread::sleep(std::time::Duration::from_millis(50));
        let bumped = dispatch(
            &routes,
            &[],
            &NotFound::Nest,
            &request("POST", "/bump"),
            b"",
        );
        assert_eq!((bumped.status, body(&bumped)), (201, "1"));
        let out = waiting.join().unwrap();
        assert_eq!((out.status, body(&out)), (200, "1"));
        assert_eq!(out.header("x-trace"), Some("on"));
    }

    #[test]
    fn a_result_that_contains_itself_is_a_500() {
        let routes = vec![
            Route::new(Method::Get, "/cycle", 200, |_| {
                let list = Value::array(vec![]);
                crate::js::push(&list, "list.push", vec![list.clone()])?;
                Ok(list)
            })
            .header("X-Trace", "on"),
        ];
        let out = dispatch(
            &routes,
            &[],
            &NotFound::Nest,
            &request("GET", "/cycle"),
            b"",
        );
        assert_eq!(out.status, 500);
        assert_eq!(out.header("x-trace"), Some("on"));
        assert_eq!(
            body(&out),
            r#"{"statusCode":500,"message":"Internal server error"}"#
        );
    }

    #[test]
    fn bad_param_encoding_is_400_for_any_method() {
        let out = dispatch(
            &routes(),
            &[],
            &NotFound::Nest,
            &request("POST", "/cats/%FF"),
            b"",
        );
        assert_eq!(out.status, 400);
        assert_eq!(
            body(&out),
            r#"{"message":"Failed to decode param '%FF'","error":"Bad Request","statusCode":400}"#
        );
        assert_eq!(out.header("x-trace"), None);
    }
}
