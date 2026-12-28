//! The request as a route handler's parameter decorators see it, and as
//! `context.switchToHttp().getRequest()` gives it to guards and interceptors.

use std::sync::{
    Mutex, OnceLock, PoisonError,
    atomic::{AtomicBool, Ordering},
};

use std::sync::{Arc, Weak};

use crate::{
    express::{HeaderValue, Outgoing, RequestHead},
    js::{JsString, Object, Value},
    querystring, response,
};

/// The key under which the request object keeps its query string. Express's
/// `req.query` is a getter that parses the query string again on every read; the
/// translated code reads it through [`request_query`]. The frontend rejects any other
/// use of this name.
const QUERY_STRING_KEY: &str = "\u{0}queryString";

/// What `@Param()`, `@Query()`, `@Body()` and `@Headers()` read from. It owns its data,
/// so that guards, interceptors and pipes that run after an `await` can still read it.
pub struct Request {
    head: RequestHead,
    params: Vec<(String, JsString)>,
    body: Value,
    /// What Nest's `verify` kept as `req.rawBody` (`rawBody: true`).
    raw_body: Option<Vec<u8>>,
    /// The body no body parser read, which multer may: `None` once one did.
    unread: Option<Body>,
    /// What multer set (`req.body`, `req.file`, `req.files`), once it ran.
    uploaded: OnceLock<Uploaded>,
    params_object: OnceLock<Value>,
    headers_object: OnceLock<Value>,
    js_object: OnceLock<Value>,
    /// The `Arc` the router holds this request in ([`Request::know_self`]): the request
    /// object then leads back to it ([`of_object`]).
    this: OnceLock<Weak<Request>>,
    /// Whether an error reply carries the route's `@Header()` headers: Nest sets them
    /// after the guards ran, so an exception from a guard goes out without them.
    route_headers: AtomicBool,
    /// Whether `set_headers` has the route's headers, set over those of a guard.
    merged: AtomicBool,
    /// Headers set on the response while the pipeline runs (`res.setHeader()` through
    /// the HTTP adapter, or a handler's `@Res()`), in order, each with its lines. They
    /// stay on whatever reply goes out.
    set_headers: Mutex<Vec<(String, Vec<String>)>>,
    /// The route's status and `@Header()` headers, which Nest sets on `res` after the
    /// guards (for a handler that has `@Res()`).
    route: OnceLock<(u16, Vec<(String, String)>)>,
    /// What a handler did with `@Res()`.
    response: Mutex<response::State>,
    /// The request as the application's middleware (`app.use()`) sees it, before the
    /// router: its response headers are all in `set_headers` once one changed them
    /// (`whole`), so that removing `X-Powered-By` (helmet) sticks.
    express: bool,
    whole: AtomicBool,
    /// On Fastify: `request.query`, a plain property the router set once.
    fastify_query: Option<Value>,
}

/// A body nobody read yet; `None` when the request has none.
type Body = Option<crate::payload::Unread>;

/// What multer set on the request.
struct Uploaded {
    body: Value,
    file: Option<Value>,
    files: Option<Value>,
}

impl Uploaded {
    fn write(&self, object: &mut Object) {
        object.set(JsString::from("body"), self.body.clone());
        if let Some(file) = &self.file {
            object.set(JsString::from("file"), file.clone());
        }
        if let Some(files) = &self.files {
            object.set(JsString::from("files"), files.clone());
        }
    }
}

/// Request objects of the router's requests, by address, and the request each belongs to
/// ([`Request::know_self`]). An entry goes when its request is dropped.
static OBJECTS: Mutex<Vec<(usize, Weak<Request>)>> = Mutex::new(Vec::new());

fn register(object: &Value, this: &Weak<Request>) {
    if let Some(address) = object.address() {
        let mut objects = OBJECTS.lock().unwrap_or_else(PoisonError::into_inner);
        objects.retain(|(a, r)| *a != address && r.strong_count() > 0);
        objects.push((address, this.clone()));
    }
}

/// The request whose request object `value` is (`context.switchToHttp().getRequest()`
/// of a route's guard), if it is one.
pub fn of_object(value: &Value) -> Option<Arc<Request>> {
    let address = value.address()?;
    OBJECTS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .find(|(a, _)| *a == address)
        .and_then(|(_, request)| request.upgrade())
}

impl Drop for Request {
    fn drop(&mut self) {
        if self.this.get().is_some() && self.js_object.get().is_some() {
            OBJECTS
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .retain(|(_, request)| request.strong_count() > 0);
        }
    }
}

/// The request behind the response object of `@Res()`.
#[derive(Clone)]
pub struct ResponseRef(pub Arc<Request>);

impl std::fmt::Debug for ResponseRef {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ServerResponse")
    }
}

impl Request {
    pub fn new(head: RequestHead, params: Vec<(String, JsString)>, body: Value) -> Self {
        Request {
            head,
            params,
            body,
            raw_body: None,
            unread: None,
            uploaded: OnceLock::new(),
            params_object: OnceLock::new(),
            headers_object: OnceLock::new(),
            js_object: OnceLock::new(),
            this: OnceLock::new(),
            route_headers: AtomicBool::new(true),
            merged: AtomicBool::new(false),
            set_headers: Mutex::new(Vec::new()),
            route: OnceLock::new(),
            response: Mutex::new(response::State::default()),
            express: false,
            whole: AtomicBool::new(false),
            fastify_query: None,
        }
    }

    /// The request of a route on Fastify: a `FastifyRequest` where the application sees
    /// it ([`Request::js_object`]).
    pub(crate) fn fastify(
        head: RequestHead,
        params: Vec<(String, JsString)>,
        query: Value,
        body: Value,
    ) -> Self {
        let mut request = Request::new(head, params, body);
        request.fastify_query = Some(query);
        request
    }

    /// The request before the router, as `app.use()` middleware gets it: no route
    /// parameters yet, the body as far as a parser read it.
    pub(crate) fn express(head: RequestHead, body: Value, raw_body: Option<Vec<u8>>) -> Self {
        let mut request = Request::new(head, Vec::new(), body);
        request.raw_body = raw_body;
        request.express = true;
        request
    }

    /// The route's request takes over the object middleware saw (`req`), with what the
    /// router adds (`req.params`, the parsed `req.body`), and its headers object.
    pub(crate) fn adopt(self, from: Option<&Request>) -> Self {
        let Some(from) = from else { return self };
        if let Some(headers) = from.headers_object.get() {
            let _ = self.headers_object.set(headers.clone());
        }
        if let Some(object) = from.js_object.get() {
            if let Value::Object(shared) = object {
                let mut shared = shared.borrow();
                shared.set(JsString::from("params"), self.params());
                shared.set(JsString::from("body"), self.body.clone());
                if let Some(raw) = &self.raw_body {
                    shared.set(
                        JsString::from("rawBody"),
                        crate::js::node::buffer(raw.clone()),
                    );
                }
            }
            let _ = self.js_object.set(object.clone());
        }
        self
    }

    /// `req.body` (and `req.rawBody`) after a parser read the body, on the object the
    /// middleware may already hold.
    pub(crate) fn parsed(&self, body: &Value, raw: Option<&Vec<u8>>) {
        if let Some(Value::Object(shared)) = self.js_object.get() {
            let mut shared = shared.borrow();
            shared.set(JsString::from("body"), body.clone());
            if let Some(raw) = raw {
                shared.set(
                    JsString::from("rawBody"),
                    crate::js::node::buffer(raw.clone()),
                );
            }
        }
    }

    /// `req.rawBody`, which a body parser of Nest's kept.
    pub(crate) fn with_raw_body(mut self, raw_body: Option<Vec<u8>>) -> Self {
        self.raw_body = raw_body;
        self
    }

    /// The body, which no body parser read (`None`: one did).
    pub(crate) fn with_unread(mut self, unread: Option<Body>) -> Self {
        self.unread = unread;
        self
    }

    /// The body when no body parser read it.
    pub(crate) fn unread(&self) -> Option<&Body> {
        self.unread.as_ref()
    }

    /// multer's `req.body`, `req.file` and `req.files` (`None`: not set), also on the
    /// object guards and interceptors hold.
    pub fn set_uploaded(&self, body: Value, file: Option<Value>, files: Option<Value>) {
        let uploaded = Uploaded { body, file, files };
        if let Some(Value::Object(shared)) = self.js_object.get() {
            uploaded.write(&mut shared.borrow());
        }
        let _ = self.uploaded.set(uploaded);
    }

    /// `@UploadedFile()`: `req.file`, which multer sets, or the application itself on the
    /// request object it holds (a guard, a middleware).
    pub fn uploaded_file(&self) -> Value {
        self.set_on_object("file")
            .or_else(|| self.uploaded.get().and_then(|u| u.file.clone()))
            .unwrap_or(Value::Undefined)
    }

    /// `@UploadedFiles()`: `req.files`, as [`Request::uploaded_file`].
    pub fn uploaded_files(&self) -> Value {
        self.set_on_object("files")
            .or_else(|| self.uploaded.get().and_then(|u| u.files.clone()))
            .unwrap_or(Value::Undefined)
    }

    /// The property `name` of the request object, once somebody holds one: what multer set
    /// is on it too ([`Uploaded::write`]).
    fn set_on_object(&self, name: &str) -> Option<Value> {
        let object = self.js_object.get()?;
        Some(
            object
                .get(&JsString::from(name))
                .unwrap_or(Value::Undefined),
        )
    }

    /// `@Ip()`: `req.ip` under the `trust proxy` setting.
    pub fn ip(&self) -> Value {
        if self.fastify_query.is_some() {
            return self.fastify_ip();
        }
        crate::settings::ip(&self.head)
    }

    /// The route's status and `@Header()` headers (see [`Request::out`]).
    pub(crate) fn with_route(self, status: u16, headers: &[(String, String)]) -> Self {
        let _ = self.route.set((status, headers.to_vec()));
        self
    }

    pub(crate) fn head(&self) -> &RequestHead {
        &self.head
    }

    /// The head with what the application changed in `request.headers` since, as Express
    /// reads it when it answers (`req.fresh`, `res.redirect()`); `None` where that is
    /// nothing.
    pub(crate) fn changed_head(&self) -> Result<Option<RequestHead>, crate::Thrown> {
        if self.headers_object.get().is_none() {
            return Ok(None);
        }
        let headers = self.headers();
        let sent = self.head.header_entries();
        let mut changed: Option<RequestHead> = None;
        for name in READ_BY_THE_REPLY {
            let now = match headers.get(&JsString::from(*name)) {
                Ok(Value::String(now)) => Some(now),
                Ok(Value::Undefined) => None,
                _ => {
                    return Err(crate::Thrown::unsupported(format!(
                        "answering a request whose `headers['{name}']` is no string any more"
                    )));
                }
            };
            let sent = sent.iter().find_map(|(own, value)| match value {
                HeaderValue::One(value) if own == name => Some(value),
                _ => None,
            });
            if sent == now.as_ref() {
                continue;
            }
            let head = changed.get_or_insert_with(|| self.head.clone());
            head.headers.retain(|(own, _)| own != name);
            head.headers
                .extend(now.map(|now| ((*name).to_owned(), now)));
        }
        Ok(changed)
    }

    /// The response's status and headers now: `X-Powered-By` (Express sets it before
    /// any route), the route's status and headers once the guards passed, then what
    /// the handler and the pipeline set.
    pub(crate) fn out(&self) -> response::Out {
        let (status, route) = self.route.get().cloned().unwrap_or((200, Vec::new()));
        let state = self.response.lock().unwrap_or_else(PoisonError::into_inner);
        let start = if !self.express {
            crate::settings::init_headers()
        } else if self.whole.load(Ordering::Relaxed) {
            Vec::new()
        } else {
            crate::settings::express_init_headers()
        };
        let mut out = response::Out {
            status: state.status.unwrap_or(status),
            headers: start
                .into_iter()
                .map(|(name, value)| (name, vec![value]))
                .collect(),
        };
        drop(state);
        if self.has_route_headers() && !self.merged.load(Ordering::Relaxed) {
            for (name, value) in route {
                out.set(&name, vec![value]);
            }
        }
        for (name, values) in self
            .set_headers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
        {
            out.set(name, values.clone());
        }
        out
    }

    /// Keeps the headers of `out` (after a handler set one).
    pub(crate) fn keep(&self, out: response::Out) {
        if self.express {
            self.whole.store(true, Ordering::Relaxed);
        }
        *self
            .set_headers
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = out.headers;
    }

    /// `res.status(code)` of the handler.
    pub(crate) fn set_status(&self, status: u16) {
        self.response
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .status = Some(status);
    }

    /// `res.statusCode` now: the status of the response sent, else the one the handler
    /// set (`res.status()`), else the route's once Nest set it after the guards, else
    /// Node's default 200.
    pub(crate) fn status_code(&self) -> u16 {
        let state = self.response.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(ended) = &state.ended {
            return ended.status;
        }
        if let Some(status) = state.status {
            return status;
        }
        drop(state);
        if self.has_route_headers() {
            self.route.get().map_or(200, |(status, _)| *status)
        } else {
            200
        }
    }

    /// The response the handler sent, if it did.
    pub(crate) fn ended(&self) -> Option<Outgoing> {
        self.response
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .ended
            .clone()
    }

    pub(crate) fn end(&self, outgoing: Outgoing) {
        self.response
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .ended = Some(outgoing);
    }

    /// `res.setHeader(name, value)` while the pipeline runs: it replaces a header of
    /// the same name (case-insensitively), also a route's `@Header()`.
    pub fn set_response_header(&self, name: &str, value: &str) {
        let mut headers = self
            .set_headers
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        headers.retain(|(n, _)| !n.eq_ignore_ascii_case(name));
        headers.push((name.to_owned(), vec![value.to_owned()]));
    }

    /// The headers a reply carries: the route's `@Header()` headers (when Nest set
    /// them), then the ones set while the pipeline ran, each replacing its namesake.
    pub(crate) fn reply_headers(&self, route: &[(String, String)]) -> Vec<(String, String)> {
        let mut headers = if self.has_route_headers() && !self.merged.load(Ordering::Relaxed) {
            route.to_vec()
        } else {
            Vec::new()
        };
        for (name, values) in self
            .set_headers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
        {
            headers.retain(|(n, _)| !n.eq_ignore_ascii_case(name));
            headers.extend(values.iter().map(|value| (name.clone(), value.clone())));
        }
        headers
    }

    /// The route's guards run before Nest sets the status and the `@Header()` headers.
    pub fn hold_route_headers(&self) {
        self.route_headers.store(false, Ordering::Relaxed);
    }

    /// The guards passed: `setStatus` and `setHeaders`, which replaces a header a guard
    /// set (`@nestjs/throttler`'s) where it is, and adds the others after them.
    pub fn release_route_headers(&self) {
        let mut headers = self
            .set_headers
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if !headers.is_empty()
            && let Some((status, route)) = self.route.get()
            && !self.merged.swap(true, Ordering::Relaxed)
        {
            let mut out = response::Out {
                status: *status,
                headers: std::mem::take(&mut *headers),
            };
            for (name, value) in route {
                out.set(name, vec![value.clone()]);
            }
            *headers = out.headers;
        }
        drop(headers);
        self.route_headers.store(true, Ordering::Relaxed);
    }

    pub(crate) fn has_route_headers(&self) -> bool {
        self.route_headers.load(Ordering::Relaxed)
    }

    /// `context.switchToHttp().getRequest()`: Express's `req`, as far as translated
    /// code may see it (the frontend checks every property read and write). It has
    /// `method`, `url`, `originalUrl`, `headers`, `params` and `body` (the same objects
    /// the parameter decorators read), and keeps whatever the application sets on it,
    /// such as `request.user`. The same object for every guard and interceptor.
    pub fn js_object(&self) -> Value {
        let mut created = false;
        let object = self
            .js_object
            .get_or_init(|| {
                created = true;
                if let Some(query) = &self.fastify_query {
                    return self.fastify_object(query);
                }
                let mut object = Object::new();
                object.make_request(false);
                let url = Value::String(JsString::from(self.head.original_url.as_str()));
                object.set(JsString::from("method"), Value::str(&self.head.method));
                object.set(JsString::from("url"), url.clone());
                object.set(JsString::from("originalUrl"), url);
                object.set(JsString::from("headers"), self.headers());
                object.set(JsString::from("params"), self.params());
                object.set(JsString::from("body"), self.body.clone());
                if let Some(uploaded) = self.uploaded.get() {
                    uploaded.write(&mut object);
                }
                // Express's getters, which read the `trust proxy` setting.
                object.set(JsString::from("ip"), crate::settings::ip(&self.head));
                object.set(JsString::from("ips"), crate::settings::ips(&self.head));
                let protocol = crate::settings::protocol(&self.head);
                object.set(JsString::from("secure"), Value::Bool(protocol == "https"));
                object.set(JsString::from("protocol"), Value::str(&protocol));
                object.set(
                    JsString::from("hostname"),
                    crate::settings::hostname(&self.head),
                );
                if let Some(raw) = &self.raw_body {
                    object.set(
                        JsString::from("rawBody"),
                        crate::js::node::buffer(raw.clone()),
                    );
                }
                let qs = self
                    .head
                    .query_string()
                    .map(JsString::from)
                    .unwrap_or_default();
                object.set(JsString::from(QUERY_STRING_KEY), Value::String(qs));
                Value::from_object(object)
            })
            .clone();
        if created && let Some(this) = self.this.get() {
            register(&object, this);
        }
        object
    }

    /// Fastify's request as far as translated code may see it: the frontend lets it read
    /// these properties and the ones the application sets.
    fn fastify_object(&self, query: &Value) -> Value {
        let host = self
            .head
            .header("host")
            .map(|host| host.to_string_lossy())
            .unwrap_or_default();
        let hostname = if host.starts_with('[') {
            host.find(']').map_or("", |end| &host[..=end])
        } else {
            host.split(':').next().unwrap_or_default()
        };
        let url = Value::str(&self.head.original_url);
        let request = Value::object(vec![
            ("params", self.params()),
            ("query", query.clone()),
            ("body", self.body.clone()),
            ("url", url.clone()),
            ("originalUrl", url),
            ("method", Value::str(&self.head.method)),
            ("headers", self.headers()),
            ("ip", self.fastify_ip()),
            ("host", Value::str(&host)),
            ("hostname", Value::str(hostname)),
            ("protocol", Value::str("http")),
        ]);
        if let Value::Object(object) = &request {
            object.borrow().make_request(true);
        }
        request
    }

    /// `request.ip` on Fastify: the socket's address.
    fn fastify_ip(&self) -> Value {
        self.head
            .remote_address
            .as_deref()
            .map_or(Value::Undefined, Value::str)
    }

    /// The router's request: from now on its request object (`req` of guards, `@Req()`)
    /// leads back to it ([`of_object`]), for package code that answers through the
    /// response the way `res.header()` does (`@nestjs/throttler`'s headers).
    pub(crate) fn know_self(self: &Arc<Self>) {
        let this = Arc::downgrade(self);
        if let Some(object) = self.js_object.get() {
            register(object, &this);
        }
        let _ = self.this.set(this);
    }

    /// `@Param()`: `req.params`, an object without a prototype, the same one each time.
    pub fn params(&self) -> Value {
        self.params_object
            .get_or_init(|| {
                let mut object = match self.fastify_query {
                    // find-my-way's `new NullObject()`.
                    Some(_) => {
                        Object::with_null_prototype_of("NullObject <[Object: null prototype] {}>")
                    }
                    None => Object::with_null_prototype(),
                };
                for (name, value) in &self.params {
                    object.set(JsString::from(name.as_str()), Value::String(value.clone()));
                }
                Value::from_object(object)
            })
            .clone()
    }

    /// `@Param(name)`: `req.params[name]` (a guard may have changed it).
    pub fn param(&self, name: &str) -> Value {
        self.params()
            .get(&JsString::from(name))
            .unwrap_or(Value::Undefined)
    }

    /// `@Query()`: `req.query`, an Express getter that parses the query string again on
    /// every read, so each read is a new object.
    pub fn query(&self) -> Value {
        if let Some(query) = &self.fastify_query {
            return query.clone();
        }
        // The application may have assigned `req.url`.
        if let Some(Value::Object(object)) = self.js_object.get() {
            return query_of(&object.borrow());
        }
        // `query parser` off: no parser, `{}`.
        if !crate::settings::query_parser() {
            return Value::from_object(Object::new());
        }
        let qs = self
            .head
            .query_string()
            .map(JsString::from)
            .unwrap_or_default();
        Value::from_object(querystring::parse(&qs))
    }

    /// `@Query(name)`: `req.query[name]`.
    pub fn query_value(&self, name: &str) -> Value {
        self.query()
            .get(&JsString::from(name))
            .unwrap_or(Value::Undefined)
    }

    /// `@Body()`: `req.body`.
    pub fn body(&self) -> Value {
        match self.uploaded.get() {
            Some(uploaded) => uploaded.body.clone(),
            None => self.body.clone(),
        }
    }

    /// `@Body(name)`: Nest's `getBodyProperty`. Plain objects are indexed; anything
    /// else only by its own properties (an array's indices and `length`).
    pub fn body_value(&self, name: &str) -> Value {
        let key = JsString::from(name);
        let body = self.body();
        match &body {
            Value::Undefined | Value::Null => body.clone(),
            Value::Object(_) => body.get(&key).unwrap_or(Value::Undefined),
            other if other.has_own(&key) => other.get(&key).unwrap_or(Value::Undefined),
            _ => Value::Undefined,
        }
    }

    /// `@Headers()`: `req.headers`, the same object each time (or the one the application
    /// assigned).
    pub fn headers(&self) -> Value {
        if let Some(Value::Object(object)) = self.js_object.get()
            && let Some(headers) = object.borrow().get(&JsString::from("headers"))
        {
            return headers.clone();
        }
        self.headers_object
            .get_or_init(|| {
                let mut object = Object::new();
                for (name, value) in self.head.header_entries() {
                    let value = match value {
                        HeaderValue::One(value) => Value::String(value),
                        HeaderValue::Many(values) => {
                            Value::array(values.into_iter().map(Value::String).collect())
                        }
                    };
                    object.set(JsString::from(name.as_str()), value);
                }
                Value::from_object(object)
            })
            .clone()
    }

    /// `@Headers(name)`: `req.headers[name.toLowerCase()]` (the translator passes the
    /// name already lower-cased).
    pub fn header(&self, lower_case_name: &str) -> Value {
        self.headers()
            .get(&JsString::from(lower_case_name))
            .unwrap_or(Value::Undefined)
    }
}

/// Every property name of an Express 5 `req` on Node 22 to 26, own and inherited (the
/// frontend's `EXPRESS_REQUEST_NAMES`).
pub const EXPRESS_NAMES: &[&str] = &[
    "_addHeaderLine",
    "_addHeaderLineDistinct",
    "_addHeaderLines",
    "_consuming",
    "_destroy",
    "_dump",
    "_dumpAndCloseReadable",
    "_dumped",
    "_events",
    "_eventsCount",
    "_maxListeners",
    "_parsedUrl",
    "_parsedOriginalUrl",
    "_read",
    "_readableState",
    "_undestroy",
    "aborted",
    "accepts",
    "acceptsCharsets",
    "acceptsEncodings",
    "acceptsLanguages",
    "addListener",
    "app",
    "baseUrl",
    "body",
    "client",
    "closed",
    "complete",
    "compose",
    "connection",
    "destroy",
    "destroyed",
    "drop",
    "emit",
    "errored",
    "eventNames",
    "every",
    "filter",
    "find",
    "flatMap",
    "forEach",
    "fresh",
    "get",
    "getMaxListeners",
    "header",
    "headers",
    "headersDistinct",
    "host",
    "hostname",
    "httpVersion",
    "httpVersionMajor",
    "httpVersionMinor",
    "ip",
    "ips",
    "is",
    "isPaused",
    "iterator",
    "joinDuplicateHeaders",
    "listenerCount",
    "listeners",
    "map",
    "method",
    "next",
    "off",
    "on",
    "once",
    "originalUrl",
    "params",
    "path",
    "pause",
    "pipe",
    "prependListener",
    "prependOnceListener",
    "protocol",
    "push",
    "query",
    "range",
    "rawHeaders",
    "rawListeners",
    "rawTrailers",
    "read",
    "readable",
    "readableAborted",
    "readableBuffer",
    "readableDidRead",
    "readableEncoding",
    "readableEnded",
    "readableFlowing",
    "readableHighWaterMark",
    "readableLength",
    "readableObjectMode",
    "reduce",
    "removeAllListeners",
    "removeListener",
    "res",
    "resume",
    "route",
    "secure",
    "setEncoding",
    "setMaxListeners",
    "setTimeout",
    "signal",
    "socket",
    "some",
    "stale",
    "statusCode",
    "statusMessage",
    "subdomains",
    "take",
    "toArray",
    "trailers",
    "trailersDistinct",
    "unpipe",
    "unshift",
    "upgrade",
    "url",
    "wrap",
    "xhr",
];

/// Every property name of a `FastifyRequest` without plugins (`REQUEST_NAMES` of the
/// frontend's fastify.mjs).
pub const FASTIFY_NAMES: &[&str] = &[
    "additionalHeaders",
    "body",
    "compileValidationSchema",
    "getDecorator",
    "getValidationFunction",
    "headers",
    "host",
    "hostname",
    "id",
    "ip",
    "is404",
    "log",
    "mediaType",
    "method",
    "originalUrl",
    "params",
    "port",
    "protocol",
    "query",
    "raw",
    "routeOptions",
    "server",
    "setDecorator",
    "signal",
    "socket",
    "url",
    "validateInput",
    "validationError",
];

/// Whether the framework's request has a property `key`.
pub(crate) fn has(fastify: bool, key: &JsString) -> bool {
    let names = if fastify {
        FASTIFY_NAMES
    } else {
        EXPRESS_NAMES
    };
    key.eq_str(QUERY_STRING_KEY) || names.iter().any(|name| key.eq_str(name))
}

/// `request[key]` of a request object ([`Object::request`]) without such a property. The
/// frontend refuses the framework's properties that are not reproduced where it knows the
/// request; this is for one passed on as `any`.
pub(crate) fn missing(request: &Object, key: &JsString) -> crate::Outcome {
    let express = request.request() == Some(false);
    if express && key.eq_str("query") && request.get(&JsString::from(QUERY_STRING_KEY)).is_some() {
        return Ok(query_of(request));
    }
    if express && key.eq_str("path") && request.get(&JsString::from("url")).is_some() {
        return path_of(request);
    }
    if has(!express, key) {
        return Err(crate::Thrown::unsupported(format!(
            "reading `{key}` of the request"
        )));
    }
    Ok(Value::Undefined)
}

/// Prepares `request[key] = value` for the request object `object` (held as `request`), or
/// refuses it where something that reads the property would not see the new value. What
/// the application's own properties hold is free, and so are `route`, `url`, `method` and
/// `headers` of Express's request once it is routed.
pub(crate) fn assign(
    request: &Value,
    object: &mut Object,
    key: &JsString,
    value: &Value,
) -> Result<(), crate::Thrown> {
    let Some(fastify) = object.request() else {
        return Ok(());
    };
    if !has(fastify, key) {
        return Ok(());
    }
    let routed = if fastify { None } else { of_object(request) };
    let done = routed.is_some_and(|routed| match key.to_string_lossy().as_str() {
        "route" => true,
        "url" => assign_url(object, value),
        "method" => method_is_free(&routed.head, value),
        "headers" => assign_headers(object, &routed.head, value),
        _ => false,
    });
    if done {
        return Ok(());
    }
    Err(crate::Thrown::unsupported(format!(
        "assigning `{key}` of the request"
    )))
}

/// `req.url = value`: Express's `query` and `path` read it from now on.
fn assign_url(object: &mut Object, value: &Value) -> bool {
    let Value::String(url) = value else {
        return false;
    };
    let url = url.to_string_lossy();
    if is_legacy_url(&url) {
        return false;
    }
    let qs = url.split_once('?').map_or("", |(_, qs)| qs);
    object.set(JsString::from(QUERY_STRING_KEY), Value::str(qs));
    true
}

/// The headers `req.fresh` compares.
const CONDITIONAL: &[&str] = &["if-none-match", "if-modified-since"];

/// The headers Express reads when it answers.
const READ_BY_THE_REPLY: &[&str] = &[
    "accept",
    "cache-control",
    "if-modified-since",
    "if-none-match",
];

/// Whether nothing but the application reads `req.method` after `req.method = value`: Express
/// sends no body when it is `HEAD`, and may answer a conditional `GET` with a 304.
fn method_is_free(head: &RequestHead, value: &Value) -> bool {
    let is = |name: &str| matches!(value, Value::String(method) if method.eq_str(name));
    is(&head.method)
        || !is("HEAD")
            && head.method != "HEAD"
            && CONDITIONAL.iter().all(|name| head.header(name).is_none())
}

/// `req.headers = value`, unless Express would read another value in one of them than the
/// client sent. `hostname` is computed from them: it is refused when it is read.
fn assign_headers(object: &mut Object, head: &RequestHead, value: &Value) -> bool {
    let Value::Object(headers) = value else {
        return false;
    };
    let headers = headers.borrow();
    if !headers.is_plain() {
        return false;
    }
    let same = |name: &str| match (head.header(name), headers.get(&JsString::from(name))) {
        (None, None) => true,
        (Some(sent), Some(Value::String(now))) => sent == *now,
        _ => false,
    };
    let read = ["x-forwarded-for", "x-forwarded-host", "x-forwarded-proto"];
    if !read.iter().all(|name| same(name)) {
        return false;
    }
    if !same("host") {
        object.remove(&JsString::from("hostname"));
    }
    true
}

/// Whether `parseurl` hands the target to Node's legacy `url.parse()`.
fn is_legacy_url(url: &str) -> bool {
    let legacy = ['\t', '\n', '\u{c}', '\r', ' ', '#', '\u{a0}', '\u{feff}'];
    !url.starts_with('/') || url.contains(legacy)
}

/// `req.url` while Express runs what is mounted at a path.
pub(crate) fn set_url(request: &Value, url: &str) {
    if let Value::Object(object) = request {
        object.borrow().set(JsString::from("url"), Value::str(url));
    }
}

/// `request.query` on the object of [`Request::js_object`]: Express parses the query
/// string again on every read, so each read is a new object.
pub fn request_query(request: &Value) -> Result<Value, crate::js::TypeError> {
    match request {
        Value::Object(object) => Ok(query_of(&object.borrow())),
        _ => request.get(&JsString::from("query")),
    }
}

fn query_of(request: &Object) -> Value {
    if !crate::settings::query_parser() {
        return Value::from_object(Object::new());
    }
    Value::from_object(match request.get(&JsString::from(QUERY_STRING_KEY)) {
        Some(Value::String(qs)) => querystring::parse(qs),
        _ => querystring::parse(&JsString::default()),
    })
}

/// `request.path` on the object of [`Request::js_object`]: Express's getter,
/// `parseurl(req).pathname`. A target `parseurl` hands to Node's legacy `url.parse()`
/// (one with `#`, spaces or not starting with `/`) is not reproduced.
pub fn request_path(request: &Value) -> Result<Value, crate::Thrown> {
    match request {
        Value::Object(object) => path_of(&object.borrow()),
        _ => crate::js::get(request, "path"),
    }
}

fn path_of(request: &Object) -> crate::Outcome {
    let url = match request.get(&JsString::from("url")) {
        Some(Value::String(url)) => url.to_string_lossy(),
        _ => String::new(),
    };
    if is_legacy_url(&url) {
        return Err(crate::Thrown::unsupported(
            "`req.path` of a request target that Express reads with `url.parse()`".to_owned(),
        ));
    }
    Ok(Value::str(
        url.split_once('?').map_or(url.as_str(), |(path, _)| path),
    ))
}

#[cfg(test)]
mod passed_on {
    use super::*;
    use crate::js;

    fn request(fastify: bool) -> Value {
        let mut object = Object::new();
        object.make_request(fastify);
        object.set(JsString::from("url"), Value::str("/a/b?c=1"));
        if !fastify {
            object.set(JsString::from(QUERY_STRING_KEY), Value::str("c=1"));
        }
        Value::from_object(object)
    }

    fn unsupported<T>(result: Result<T, crate::Thrown>) -> bool {
        matches!(result, Err(crate::Thrown::Unsupported(_)))
    }

    #[test]
    fn a_property_that_is_not_reproduced_never_reads_as_undefined() {
        for (fastify, names) in [(false, EXPRESS_NAMES), (true, FASTIFY_NAMES)] {
            let request = &request(fastify);
            for name in names {
                let read = js::get(request, name);
                let known = *name == "url" || (!fastify && ["query", "path"].contains(name));
                assert_eq!(unsupported(read), !known, "{name}");
                assert!(unsupported(js::set(request, name, Value::Null)), "{name}");
            }
            assert!(matches!(js::get(request, "user"), Ok(Value::Undefined)));
            js::set(request, "user", Value::Null).unwrap();
            assert!(matches!(js::get(request, "user"), Ok(Value::Null)));
        }
    }

    #[test]
    fn what_only_the_application_reads_can_be_assigned_once_routed() {
        let head = |headers: &[(&str, &str)]| RequestHead {
            method: "POST".to_owned(),
            headers: headers
                .iter()
                .map(|(name, value)| ((*name).to_owned(), JsString::from(*value)))
                .collect(),
            ..RequestHead::default()
        };
        let set = |request: &Arc<Request>, key: &str, value: Value| {
            !unsupported(js::set(&request.js_object(), key, value))
        };
        let sent = [("accept", "*/*"), ("host", "a:1")];
        let routed = Arc::new(Request::new(head(&sent), Vec::new(), Value::Undefined));
        assert!(!set(&routed, "method", Value::str("GET")));
        routed.know_self();
        assert!(set(&routed, "method", Value::str("GET")));
        assert!(!set(&routed, "method", Value::str("HEAD")));
        assert!(set(&routed, "route", Value::Null));
        assert!(!set(&routed, "body", Value::Null));
        assert!(set(&routed, "url", Value::str("/b?c=2")));
        let read = |key: &str| js::get(&routed.js_object(), key);
        assert!(matches!(read("path"), Ok(Value::String(path)) if path.eq_str("/b")));
        assert!(matches!(routed.query_value("c"), Value::String(c) if c.eq_str("2")));
        let headers = |list: Vec<(&str, Value)>| Value::object(list);
        assert!(set(
            &routed,
            "headers",
            headers(vec![("x", Value::str("y"))])
        ));
        assert!(matches!(routed.header("x"), Value::String(x) if x.eq_str("y")));
        assert!(unsupported(read("hostname")));
        let conditional = headers(vec![("if-none-match", Value::str("*"))]);
        assert!(set(&routed, "headers", conditional));
        let changed = |request: &Request| request.changed_head().unwrap();
        let now = changed(&routed).unwrap();
        assert!(
            now.header("if-none-match")
                .is_some_and(|value| value.eq_str("*"))
        );
        assert!(now.header("accept").is_none());

        let sent = [("accept", "text/html"), ("if-none-match", "*")];
        let routed = Arc::new(Request::new(head(&sent), Vec::new(), Value::Undefined));
        routed.know_self();
        assert!(!set(&routed, "method", Value::str("GET")));
        assert!(changed(&routed).is_none());
        let headers = routed.headers();
        assert!(changed(&routed).is_none());
        js::set(&headers, "x", Value::Null).unwrap();
        assert!(changed(&routed).is_none());
        js::set(&headers, "if-none-match", Value::Null).unwrap();
        assert!(routed.changed_head().is_err());
    }

    #[test]
    fn a_copy_has_the_applications_own_properties_and_refuses_the_rest() {
        let request = request(false);
        js::set(&request, "user", Value::Bool(true)).unwrap();
        let copy = js::syntax::object_rest(&request, &[]);
        assert!(matches!(js::get(&copy, "user"), Ok(Value::Bool(true))));
        assert!(unsupported(js::get(&copy, "url")));
        assert!(unsupported(js::get(&copy, "query")));
        assert!(js::json_stringify(&request).is_err());
    }
}
