//! The request as a route handler's parameter decorators see it, and as
//! `context.switchToHttp().getRequest()` gives it to guards and interceptors.

use std::sync::{
    Mutex, OnceLock, PoisonError,
    atomic::{AtomicBool, Ordering},
};

use crate::{
    express::{HeaderValue, RequestHead},
    js::{JsString, Object, Value},
    querystring,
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
    params_object: OnceLock<Value>,
    headers_object: OnceLock<Value>,
    js_object: OnceLock<Value>,
    /// Whether an error reply carries the route's `@Header()` headers: Nest sets them
    /// after the guards ran, so an exception from a guard goes out without them.
    route_headers: AtomicBool,
    /// Headers set on the response while the pipeline runs (`res.setHeader()` through
    /// the HTTP adapter), in order. They stay on whatever reply goes out.
    set_headers: Mutex<Vec<(String, String)>>,
}

impl Request {
    pub fn new(head: RequestHead, params: Vec<(String, JsString)>, body: Value) -> Self {
        Request {
            head,
            params,
            body,
            params_object: OnceLock::new(),
            headers_object: OnceLock::new(),
            js_object: OnceLock::new(),
            route_headers: AtomicBool::new(true),
            set_headers: Mutex::new(Vec::new()),
        }
    }

    /// `res.setHeader(name, value)` while the pipeline runs: it replaces a header of
    /// the same name (case-insensitively), also a route's `@Header()`.
    pub fn set_response_header(&self, name: &str, value: &str) {
        let mut headers = self
            .set_headers
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        headers.retain(|(n, _)| !n.eq_ignore_ascii_case(name));
        headers.push((name.to_owned(), value.to_owned()));
    }

    /// The headers a reply carries: the route's `@Header()` headers (when Nest set
    /// them), then the ones set while the pipeline ran, each replacing its namesake.
    pub(crate) fn reply_headers(&self, route: &[(String, String)]) -> Vec<(String, String)> {
        let mut headers = if self.has_route_headers() {
            route.to_vec()
        } else {
            Vec::new()
        };
        for (name, value) in self
            .set_headers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
        {
            headers.retain(|(n, _)| !n.eq_ignore_ascii_case(name));
            headers.push((name.clone(), value.clone()));
        }
        headers
    }

    /// The route's guards run before Nest sets the status and the `@Header()` headers.
    pub fn hold_route_headers(&self) {
        self.route_headers.store(false, Ordering::Relaxed);
    }

    /// The guards passed: `setStatus` and `setHeaders`.
    pub fn release_route_headers(&self) {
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
        self.js_object
            .get_or_init(|| {
                let mut object = Object::new();
                let url = Value::String(JsString::from(self.head.original_url.as_str()));
                object.set(JsString::from("method"), Value::str(&self.head.method));
                object.set(JsString::from("url"), url.clone());
                object.set(JsString::from("originalUrl"), url);
                object.set(JsString::from("headers"), self.headers());
                object.set(JsString::from("params"), self.params());
                object.set(JsString::from("body"), self.body.clone());
                let qs = self
                    .head
                    .query_string()
                    .map(JsString::from)
                    .unwrap_or_default();
                object.set(JsString::from(QUERY_STRING_KEY), Value::String(qs));
                Value::from_object(object)
            })
            .clone()
    }

    /// `@Param()`: `req.params`, an object without a prototype, the same one each time.
    pub fn params(&self) -> Value {
        self.params_object
            .get_or_init(|| {
                let mut object = Object::with_null_prototype();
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
        self.body.clone()
    }

    /// `@Body(name)`: Nest's `getBodyProperty`. Plain objects are indexed; anything
    /// else only by its own properties (an array's indices and `length`).
    pub fn body_value(&self, name: &str) -> Value {
        let key = JsString::from(name);
        match &self.body {
            Value::Undefined | Value::Null => self.body.clone(),
            Value::Object(_) => self.body.get(&key).unwrap_or(Value::Undefined),
            other if other.has_own(&key) => other.get(&key).unwrap_or(Value::Undefined),
            _ => Value::Undefined,
        }
    }

    /// `@Headers()`: `req.headers`, the same object each time.
    pub fn headers(&self) -> Value {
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

/// `request.query` on the object of [`Request::js_object`]: Express parses the query
/// string again on every read, so each read is a new object.
pub fn request_query(request: &Value) -> Result<Value, crate::js::TypeError> {
    let qs = request.get(&JsString::from(QUERY_STRING_KEY))?;
    let qs = match qs {
        Value::String(qs) => qs,
        _ => JsString::default(),
    };
    Ok(Value::from_object(querystring::parse(&qs)))
}
