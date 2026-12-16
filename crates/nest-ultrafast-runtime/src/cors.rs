//! `app.enableCors(options)` and the `cors` option of `NestFactory.create()`: the
//! `cors` middleware (2.8) that Nest's Express adapter mounts with `app.use()`, before
//! the body parsers and the routes.
//!
//! A preflight (any `OPTIONS` request) gets the preflight headers and, unless
//! `preflightContinue`, is answered there: `optionsSuccessStatus` with
//! `Content-Length: 0`. Every other request gets the origin, credentials and exposed
//! headers, set before anything else of the response, and goes on.

use crate::express::{Outgoing, RequestHead};

/// The `origin` option, as the middleware reads it.
#[derive(Clone, Debug)]
pub enum Origin {
    /// `'*'`
    Any,
    /// Another string: sent as is, with `Vary: Origin`.
    Fixed(String),
    /// `true` (`None`): the request's origin; a list: the request's origin when it is
    /// one of them. With `Vary: Origin`.
    Allowed(Option<Vec<String>>),
}

/// The options of the middleware, resolved: an empty string is a header not sent.
#[derive(Clone, Debug)]
pub struct Cors {
    /// `None`: a falsy `origin`, which leaves every request alone.
    origin: Option<Origin>,
    methods: String,
    /// `None`: the request's `Access-Control-Request-Headers`, with `Vary`.
    allowed_headers: Option<String>,
    exposed_headers: String,
    credentials: bool,
    max_age: String,
    preflight_continue: bool,
    options_success_status: u16,
}

/// The options of `app.enableCors(options)` or the `cors` option of
/// `NestFactory.create()` computed at startup, read as the middleware reads them
/// (`Object.assign({}, defaults, options)`, then each `configure*()`). A value whose
/// behaviour is not reproduced (a RegExp or function `origin`, an options function)
/// refuses the start.
pub fn from_options(options: &crate::Value) -> Result<Option<Cors>, crate::Thrown> {
    use crate::{Thrown, Value};
    let refuse = |message: String| Err(Thrown::unsupported(message));
    let object = match options {
        // `Object.assign({}, defaults, options)` copies nothing from these.
        Value::Undefined | Value::Null => return Ok(Some(Cors::new(Some(Origin::Any)))),
        Value::Object(object)
            if object.borrow().is_plain() && object.borrow().function().is_none() =>
        {
            object.clone()
        }
        other => {
            return refuse(format!(
                "CORS options that are no plain object ({}) are not supported yet",
                crate::js::inspect::inspect(other).to_string_lossy()
            ));
        }
    };
    let entries: Vec<(String, Value)> = object
        .borrow()
        .entries()
        .map(|(key, value)| (key.to_string_lossy(), value.clone()))
        .collect();
    let text = |value: &Value| -> Option<String> {
        match value {
            Value::String(s) => Some(s.to_string_lossy()),
            _ => None,
        }
    };
    let strings = |value: &Value| -> Option<Vec<String>> {
        match value {
            Value::Array(items) => items.borrow().iter().map(text).collect(),
            _ => None,
        }
    };
    let mut cors = Cors::new(Some(Origin::Any));
    let mut allowed: Option<Value> = None;
    let mut headers: Option<Value> = None;
    for (key, value) in &entries {
        let shown = || crate::js::inspect::inspect(value).to_string_lossy();
        match key.as_str() {
            "origin" => {
                cors.origin = if !value.truthy() {
                    None
                } else if let Some(origin) = text(value) {
                    Some(if origin == "*" {
                        Origin::Any
                    } else {
                        Origin::Fixed(origin)
                    })
                } else if matches!(value, Value::Bool(true)) {
                    Some(Origin::Allowed(None))
                } else if let Some(list) = strings(value) {
                    Some(Origin::Allowed(Some(list)))
                } else {
                    return refuse(format!(
                        "`origin` of the CORS options is {}: only a string, a boolean or an array of strings is supported yet",
                        shown()
                    ));
                }
            }
            "methods" => {
                cors.methods = match (text(value), strings(value)) {
                    (Some(methods), _) => methods,
                    (_, Some(list)) => list.join(","),
                    _ => {
                        return refuse(format!(
                            "`methods` of the CORS options is {}: a string or an array of strings is supported",
                            shown()
                        ));
                    }
                }
            }
            "allowedHeaders" => allowed = Some(value.clone()),
            "headers" => headers = Some(value.clone()),
            "exposedHeaders" => {
                cors.exposed_headers = if !value.truthy() {
                    String::new()
                } else if let Some(list) =
                    text(value).or_else(|| strings(value).map(|l| l.join(",")))
                {
                    list
                } else {
                    return refuse(format!(
                        "`exposedHeaders` of the CORS options is {}: a string or an array of strings is supported",
                        shown()
                    ));
                }
            }
            "credentials" => cors.credentials = matches!(value, Value::Bool(true)),
            "maxAge" => {
                cors.max_age = match value {
                    Value::Number(_) | Value::String(_) => value
                        .to_js_string()
                        .map_err(|_| {
                            Thrown::unsupported("`maxAge` of the CORS options".to_owned())
                        })?
                        .to_string_lossy(),
                    v if !v.truthy() => String::new(),
                    _ => {
                        return refuse(format!(
                            "`maxAge` of the CORS options is {}: a number or a string is supported",
                            shown()
                        ));
                    }
                }
            }
            "preflightContinue" => cors.preflight_continue = value.truthy(),
            "optionsSuccessStatus" => match value {
                Value::Number(n) if n.fract() == 0.0 && (100.0..=999.0).contains(n) => {
                    cors.options_success_status = *n as u16;
                }
                _ => {
                    return refuse(format!(
                        "`optionsSuccessStatus` of the CORS options is {}: an integer from 100 to 999 is supported",
                        shown()
                    ));
                }
            },
            other => {
                return refuse(format!(
                    "`{other}` is not an option of the `cors` middleware that nest-ultrafast supports"
                ));
            }
        }
    }
    // `allowedHeaders || headers`: falsy reflects the request's headers.
    let chosen = allowed
        .filter(Value::truthy)
        .or_else(|| headers.filter(Value::truthy));
    cors.allowed_headers = match chosen {
        None => None,
        Some(value) => match text(&value).or_else(|| strings(&value).map(|l| l.join(","))) {
            Some(list) => Some(list),
            None => {
                return refuse(format!(
                    "`allowedHeaders` of the CORS options is {}: a string or an array of strings is supported",
                    crate::js::inspect::inspect(&value).to_string_lossy()
                ));
            }
        },
    };
    Ok(Some(cors))
}

impl Cors {
    /// The middleware's defaults (`cors()`) with `origin`.
    pub fn new(origin: Option<Origin>) -> Self {
        Cors {
            origin,
            methods: "GET,HEAD,PUT,PATCH,POST,DELETE".to_owned(),
            allowed_headers: None,
            exposed_headers: String::new(),
            credentials: false,
            max_age: String::new(),
            preflight_continue: false,
            options_success_status: 204,
        }
    }

    pub fn methods(mut self, methods: &str) -> Self {
        methods.clone_into(&mut self.methods);
        self
    }

    pub fn allowed_headers(mut self, headers: Option<&str>) -> Self {
        self.allowed_headers = headers.map(str::to_owned);
        self
    }

    pub fn exposed_headers(mut self, headers: &str) -> Self {
        headers.clone_into(&mut self.exposed_headers);
        self
    }

    pub fn credentials(mut self, credentials: bool) -> Self {
        self.credentials = credentials;
        self
    }

    pub fn max_age(mut self, max_age: &str) -> Self {
        max_age.clone_into(&mut self.max_age);
        self
    }

    pub fn preflight_continue(mut self, preflight_continue: bool) -> Self {
        self.preflight_continue = preflight_continue;
        self
    }

    pub fn options_success_status(mut self, status: u16) -> Self {
        self.options_success_status = status;
        self
    }

    /// What the middleware does with `request`: the headers it sets and, for an
    /// answered preflight, the response.
    pub(crate) fn apply(&self, request: &RequestHead) -> Applied {
        let Some(origin) = &self.origin else {
            return Applied::Next(Vec::new());
        };
        let mut headers = Headers::default();
        let preflight = request.method.eq_ignore_ascii_case("OPTIONS");
        // `configureOrigin`
        match origin {
            Origin::Any => headers.set("Access-Control-Allow-Origin", "*"),
            Origin::Fixed(value) => {
                headers.set("Access-Control-Allow-Origin", value);
                headers.vary("Origin");
            }
            Origin::Allowed(list) => {
                let requested = request.header("origin").map(|o| o.to_string_lossy());
                let allowed = match (&requested, list) {
                    (Some(_), None) => true,
                    (Some(requested), Some(list)) => list.iter().any(|o| o == requested),
                    (None, _) => false,
                };
                if let (true, Some(requested)) = (allowed, &requested)
                    && !requested.is_empty()
                {
                    headers.set("Access-Control-Allow-Origin", requested);
                }
                headers.vary("Origin");
            }
        }
        if self.credentials {
            headers.set("Access-Control-Allow-Credentials", "true");
        }
        if preflight {
            headers.set("Access-Control-Allow-Methods", &self.methods);
            match &self.allowed_headers {
                Some(allowed) => headers.set("Access-Control-Allow-Headers", allowed),
                None => {
                    headers.vary("Access-Control-Request-Headers");
                    // Node joins repeated header lines with `, `.
                    let requested: Vec<String> = request
                        .headers
                        .iter()
                        .filter(|(name, _)| name == "access-control-request-headers")
                        .map(|(_, value)| value.to_string_lossy())
                        .collect();
                    headers.set("Access-Control-Allow-Headers", &requested.join(", "));
                }
            }
            headers.set("Access-Control-Max-Age", &self.max_age);
        }
        headers.set("Access-Control-Expose-Headers", &self.exposed_headers);
        if preflight && !self.preflight_continue {
            let mut all = vec![("X-Powered-By".to_owned(), "Express".to_owned())];
            all.extend(headers.0);
            all.push(("Content-Length".to_owned(), "0".to_owned()));
            return Applied::Answered(Outgoing {
                status: self.options_success_status,
                headers: all,
                body: Vec::new(),
            });
        }
        Applied::Next(headers.0)
    }
}

/// What [`Cors::apply`] decided.
pub(crate) enum Applied {
    /// The headers set; the request goes on to the body parsers and the routes.
    Next(Vec<(String, String)>),
    /// A preflight answered by the middleware.
    Answered(Outgoing),
}

/// Response headers in the order they were first set, as Node keeps them.
#[derive(Default)]
struct Headers(Vec<(String, String)>);

impl Headers {
    /// `res.setHeader(name, value)` for a truthy value (`applyHeaders`).
    fn set(&mut self, name: &str, value: &str) {
        if value.is_empty() {
            return;
        }
        match self
            .0
            .iter_mut()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
        {
            Some(entry) => value.clone_into(&mut entry.1),
            None => self.0.push((name.to_owned(), value.to_owned())),
        }
    }

    /// `vary(res, field)`: the field is added to `Vary` unless it is there (or `*` is).
    fn vary(&mut self, field: &str) {
        match self
            .0
            .iter_mut()
            .find(|(n, _)| n.eq_ignore_ascii_case("Vary"))
        {
            Some((_, value)) => {
                let present = value
                    .split(',')
                    .map(str::trim)
                    .any(|f| f == "*" || f.eq_ignore_ascii_case(field));
                if !present {
                    value.push_str(", ");
                    value.push_str(field);
                }
            }
            None => self.0.push(("Vary".to_owned(), field.to_owned())),
        }
    }
}

/// The headers the middleware set, in a response built after it: right after
/// `X-Powered-By` (which Express sets first), each with the value set last, since
/// a later `res.setHeader()` of the same name keeps the header where it was.
pub(crate) fn merge(headers: Vec<(String, String)>, outgoing: &mut Outgoing) {
    let at = outgoing
        .headers
        .iter()
        .position(|(name, _)| name.eq_ignore_ascii_case("X-Powered-By"))
        .map_or(0, |index| index + 1);
    for (offset, (name, value)) in headers.into_iter().enumerate() {
        let value = match outgoing
            .headers
            .iter()
            .position(|(n, _)| n.eq_ignore_ascii_case(&name))
        {
            Some(index) => outgoing.headers.remove(index).1,
            None => value,
        };
        let index = (at + offset).min(outgoing.headers.len());
        outgoing.headers.insert(index, (name, value));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::js::JsString;

    fn request(method: &str, headers: &[(&str, &str)]) -> RequestHead {
        RequestHead {
            method: method.to_owned(),
            original_url: "/".to_owned(),
            headers: headers
                .iter()
                .map(|(n, v)| ((*n).to_owned(), JsString::from(*v)))
                .collect(),
        }
    }

    #[test]
    fn a_preflight_with_the_defaults_reflects_the_requested_headers() {
        let cors = Cors::new(Some(Origin::Any));
        let Applied::Answered(out) = cors.apply(&request(
            "OPTIONS",
            &[
                ("access-control-request-headers", "x-a"),
                ("access-control-request-headers", "x-b"),
            ],
        )) else {
            panic!("a preflight is answered");
        };
        assert_eq!(out.status, 204);
        assert_eq!(
            out.headers,
            [
                ("X-Powered-By", "Express"),
                ("Access-Control-Allow-Origin", "*"),
                (
                    "Access-Control-Allow-Methods",
                    "GET,HEAD,PUT,PATCH,POST,DELETE"
                ),
                ("Vary", "Access-Control-Request-Headers"),
                ("Access-Control-Allow-Headers", "x-a, x-b"),
                ("Content-Length", "0"),
            ]
            .map(|(n, v)| (n.to_owned(), v.to_owned()))
        );
    }

    #[test]
    fn a_listed_origin_is_reflected_and_another_is_not() {
        let cors = Cors::new(Some(Origin::Allowed(Some(vec![
            "https://a.test".to_owned(),
        ]))));
        for (origin, expected) in [("https://a.test", true), ("https://b.test", false)] {
            let Applied::Next(headers) = cors.apply(&request("GET", &[("origin", origin)])) else {
                panic!("only a preflight is answered");
            };
            let allowed = headers
                .iter()
                .any(|(n, v)| n == "Access-Control-Allow-Origin" && v == origin);
            assert_eq!(allowed, expected, "{origin}");
            assert!(headers.iter().any(|(n, v)| n == "Vary" && v == "Origin"));
        }
    }

    #[test]
    fn merged_headers_follow_x_powered_by_and_keep_a_later_value() {
        let mut out = Outgoing {
            status: 200,
            headers: vec![
                ("X-Powered-By".to_owned(), "Express".to_owned()),
                ("Vary".to_owned(), "Accept".to_owned()),
                ("Content-Type".to_owned(), "text/plain".to_owned()),
            ],
            body: Vec::new(),
        };
        merge(
            vec![
                ("Access-Control-Allow-Origin".to_owned(), "*".to_owned()),
                ("Vary".to_owned(), "Origin".to_owned()),
            ],
            &mut out,
        );
        let names: Vec<(&str, &str)> = out
            .headers
            .iter()
            .map(|(n, v)| (n.as_str(), v.as_str()))
            .collect();
        assert_eq!(
            names,
            [
                ("X-Powered-By", "Express"),
                ("Access-Control-Allow-Origin", "*"),
                ("Vary", "Accept"),
                ("Content-Type", "text/plain"),
            ]
        );
    }
}
