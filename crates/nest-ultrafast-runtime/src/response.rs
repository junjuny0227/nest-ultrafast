//! `@Res()`: the Express 5 response object as a route handler uses it, and the reply
//! of a route that has one.
//!
//! Nest sets the route's status and its `@Header()` headers on `res` after the guards,
//! then calls the handler. With `@Res({ passthrough: true })` the handler may set the
//! status, headers and cookies, and Nest sends the value it returns
//! (`ExpressAdapter.reply` without a status); with a plain `@Res()` the handler owns
//! the response: Nest ignores what it returns, and the handler sends the response
//! itself with `res.json()`, `res.send()`, `res.end()`, `res.redirect()` or
//! `res.sendStatus()`. The methods follow `express/lib/response.js` 5.x, Node's
//! `ServerResponse` (`setHeader`, `end`) and the packages Express uses (`cookie` 0.7,
//! `content-type` 2.1, `negotiator` 1.1 through `accepts` 2, `vary`, `encodeurl`).
//! Below express 5.3.0 (`@nestjs/platform-express` before 12.2.0 installs express 5.2.1,
//! [`releases::Releases::express_53`] `false`) `res.send()` and `res.redirect()` answer
//! as express 5.2.1 does: a string's Content-Type through content-type 1.0.5
//! ([`content_type_105`]), `setCharset` for a `null` body too, a Content-Length beside a
//! Transfer-Encoding, and a redirect's HTML body as one `<p>`.
//! Values that come from `mime-types`/`statuses` (a `Content-Type` a handler sets, a
//! status text) are worked out by the frontend from the application's own packages.

use std::sync::Arc;

use crate::{
    content_type_105, dispatch,
    exception::Thrown,
    express::{self, Outgoing, RequestHead},
    js::{self, JsString, Object, Value, json},
    log::{self, Level},
    releases,
    request::Request,
};

pub(crate) const TEXT_PLAIN: &str = "text/plain; charset=utf-8";

/// How a route treats the response object.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// No `@Res()`: Nest sends the return value.
    Nest,
    /// `@Res({ passthrough: true })`
    Passthrough,
    /// `@Res()`: the handler sends the response.
    Owned,
    /// `@Sse()`: an event stream of the Observable the handler returns ([`crate::sse`]).
    Sse,
}

/// What a handler did to the response: the status it set (`res.status()`) and the
/// response it sent. Headers live with the request's other response headers.
#[derive(Debug, Default)]
pub(crate) struct State {
    pub(crate) status: Option<u16>,
    pub(crate) ended: Option<Outgoing>,
}

/// The status and headers of a response that is not sent yet, as Node's
/// `OutgoingMessage` keeps them: names as last set, in first-set order, each with one
/// value or several (`Set-Cookie`, one line each).
#[derive(Clone, Debug)]
pub(crate) struct Out {
    pub(crate) status: u16,
    pub(crate) headers: Vec<(String, Vec<String>)>,
}

impl Out {
    pub(crate) fn get(&self, name: &str) -> Option<&Vec<String>> {
        self.headers
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v)
    }

    /// `res.get(name)` when the header is a string.
    fn get_one(&self, name: &str) -> Option<String> {
        self.get(name).and_then(|values| match values.as_slice() {
            [one] => Some(one.clone()),
            _ => None,
        })
    }

    /// `res.setHeader(name, value)`: replaces a header of the same name in place.
    pub(crate) fn set(&mut self, name: &str, values: Vec<String>) {
        match self
            .headers
            .iter_mut()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
        {
            Some(slot) => *slot = (name.to_owned(), values),
            None => self.headers.push((name.to_owned(), values)),
        }
    }

    fn set_one(&mut self, name: &str, value: String) {
        self.set(name, vec![value]);
    }

    /// `res.get(name)` is truthy: an array, or a non-empty string.
    fn has(&self, name: &str) -> bool {
        self.get(name)
            .is_some_and(|values| values.len() != 1 || !values[0].is_empty())
    }

    pub(crate) fn remove(&mut self, name: &str) {
        self.headers.retain(|(n, _)| !n.eq_ignore_ascii_case(name));
    }

    pub(crate) fn lines(&self) -> Vec<(String, String)> {
        self.headers
            .iter()
            .flat_map(|(name, values)| values.iter().map(move |v| (name.clone(), v.clone())))
            .collect()
    }
}

/// What `res.send()` gets.
enum Body {
    Undefined,
    /// `null`: an empty body without a `Content-Type`.
    Null,
    Text(JsString),
    /// A `Buffer`: `application/octet-stream` unless a `Content-Type` is set, no charset.
    Bytes(Vec<u8>),
}

/// `res.end(chunk)` of Node's `ServerResponse`: the headers as set, plus
/// `Content-Length` when none is set and the response can have a body (not for
/// `HEAD`, 1xx, 204 and 304, whose body Node drops).
fn end(out: &Out, request: &RequestHead, chunk: Option<Vec<u8>>) -> Outgoing {
    let mut headers = out.clone();
    let has_body = request.method != "HEAD" && !matches!(out.status, 100..=199 | 204 | 304);
    let mut body = chunk.unwrap_or_default();
    if has_body {
        if headers.get("Content-Length").is_none() && headers.get("Transfer-Encoding").is_none() {
            headers.set_one("Content-Length", body.len().to_string());
        }
    } else {
        body.clear();
    }
    Outgoing {
        status: out.status,
        headers: headers.lines(),
        body,
    }
}

/// `res.send(body)` of Express 5 for a string, `null` or `undefined`.
fn send(out: &mut Out, request: &RequestHead, body: Body) -> Result<Outgoing, Thrown> {
    let express_53 = releases::get().express_53;
    let chunk = match body {
        Body::Text(text) if express_53 => {
            let content_type = match out.get_one("Content-Type") {
                Some(given) => express_content_type(&set_charset(&given)?),
                None => express::TEXT_HTML.to_owned(),
            };
            out.set_one("Content-Type", content_type);
            Some(text.to_utf8())
        }
        Body::Text(text) => {
            if !out.has("Content-Type") {
                // `this.type('html')`
                out.set_one("Content-Type", express::TEXT_HTML.to_owned());
            }
            set_charset_521(out)?;
            Some(text.to_utf8())
        }
        Body::Bytes(bytes) => {
            if !out.has("Content-Type") {
                // `this.type('bin')`
                out.set_one("Content-Type", "application/octet-stream".to_owned());
            }
            Some(bytes)
        }
        Body::Null => {
            // express 5.2.1 makes `null` the string `''` before it reflects the charset.
            if !express_53 {
                set_charset_521(out)?;
            }
            Some(Vec::new())
        }
        Body::Undefined => None,
    };
    let generate_etag = !out.has("ETag");
    if let Some(chunk) = &chunk {
        // express 5.3.0 leaves Content-Length out beside a Transfer-Encoding.
        if !express_53 || !out.has("Transfer-Encoding") {
            out.set_one("Content-Length", chunk.len().to_string());
        }
        if generate_etag {
            out.set_one("ETag", express::weak_etag(chunk));
        }
    }
    if request_fresh(out, request)? {
        out.status = 304;
    }
    let mut chunk = chunk;
    if matches!(out.status, 204 | 304) {
        out.remove("Content-Type");
        out.remove("Content-Length");
        out.remove("Transfer-Encoding");
        chunk = Some(Vec::new());
    }
    if out.status == 205 {
        out.set_one("Content-Length", "0".to_owned());
        out.remove("Transfer-Encoding");
        chunk = Some(Vec::new());
    }
    Ok(if request.method == "HEAD" {
        end(out, request, None)
    } else {
        end(out, request, chunk)
    })
}

/// `req.fresh`
fn request_fresh(out: &Out, request: &RequestHead) -> Result<bool, Thrown> {
    if request.method != "GET" && request.method != "HEAD" {
        return Ok(false);
    }
    if !((200..300).contains(&out.status) || out.status == 304) {
        return Ok(false);
    }
    express::fresh(
        request,
        out.get_one("ETag").as_deref(),
        out.get_one("Last-Modified").as_deref(),
    )
    .map_err(|what| {
        Thrown::unsupported(format!("{what} in `Last-Modified` or `If-Modified-Since`"))
    })
}

/// `res.json(value)`
fn json_reply(out: &mut Out, request: &RequestHead, value: &Value) -> Result<Outgoing, Thrown> {
    let body = json::stringify(value)?;
    if !out.has("Content-Type") {
        out.set_one("Content-Type", express::APPLICATION_JSON.to_owned());
    }
    send(out, request, body.map_or(Body::Undefined, Body::Text))
}

/// `res.send(value)` for any value: objects, numbers and booleans as JSON.
fn send_value(out: &mut Out, request: &RequestHead, value: &Value) -> Result<Outgoing, Thrown> {
    match value {
        Value::Undefined => send(out, request, Body::Undefined),
        Value::Null => send(out, request, Body::Null),
        Value::String(text) => send(out, request, Body::Text(text.clone())),
        _ => match js::node::bytes_of(value) {
            Some(bytes) => send(out, request, Body::Bytes(bytes)),
            None => json_reply(out, request, value),
        },
    }
}

/// `ExpressAdapter.reply(response, body, statusCode)` of @nestjs/platform-express.
fn nest_reply(
    out: &mut Out,
    request: &RequestHead,
    body: &Value,
    status: Option<u16>,
) -> Result<Outgoing, Thrown> {
    if let Some(status) = status {
        out.status = status;
    }
    if body.is_nullish() {
        return send(out, request, Body::Undefined);
    }
    let is_object = body.is_object();
    if let Some(content_type) = out.get_one("Content-Type")
        && content_type_mismatch(&content_type, body, status)?
    {
        warn_content_type();
        out.set_one("Content-Type", "application/json".to_owned());
    }
    if is_object {
        json_reply(out, request, body)
    } else {
        let text = body.to_js_string()?;
        send(out, request, Body::Text(text))
    }
}

/// Whether `ExpressAdapter.reply(response, body, status)` finds the `Content-Type` set
/// before it at odds with its JSON reply, as the installed `@nestjs/platform-express`
/// decides: then it warns ([`warn_content_type`]) and sets `application/json`; else the
/// type stays, and `res.json()` sends it (with its charset reflected).
///
/// - JSON is a media type that, lower-cased, starts with `application/json` or ends with
///   `+json` (`isJsonContentType`, 12.1.2); before 12.1.2 ([`releases::Releases::json_content_type`])
///   a header that starts with `application/json` as written.
/// - At odds is a body whose `statusCode` is 400 or more, or (from 12.2.0,
///   [`releases::Releases::object_body_warning`]) an object body when `status` is.
pub(crate) fn content_type_mismatch(
    content_type: &str,
    body: &Value,
    status: Option<u16>,
) -> Result<bool, Thrown> {
    let releases = releases::get();
    let json_type = if releases.json_content_type {
        // `contentType.split(';')[0].trim().toLowerCase()`
        let media: String = content_type
            .split(';')
            .next()
            .unwrap_or("")
            .trim_matches(|c: char| {
                u16::try_from(u32::from(c)).is_ok_and(js::number::is_js_whitespace)
            })
            .to_lowercase();
        media.starts_with("application/json") || media.ends_with("+json")
    } else {
        content_type.starts_with("application/json")
    };
    if json_type {
        return Ok(false);
    }
    let status_code = js::get(body, "statusCode")?;
    let error_body = js::ge(&status_code, &Value::Number(400.0))?.truthy();
    let is_object = matches!(body, Value::Object(_) | Value::Array(_));
    Ok(error_body
        || (releases.object_body_warning && is_object && status.is_some_and(|s| s >= 400)))
}

/// `ExpressAdapter.reply()`'s warning about a `Content-Type` it replaces.
pub(crate) fn warn_content_type() {
    log::nest(
        Level::Warn,
        "ExpressAdapter",
        "Content-Type doesn't match Reply body, you might need a custom ExceptionFilter for non-JSON responses",
    );
}

/// The `Content-Type` `res.json()` (or `res.send(string)`) of the installed express
/// sends for a type set before it: `setCharset(type, 'utf-8')` (content-type 2, or
/// 1.0.5 below express 5.3.0, whose `TypeError` leaves `res.json()`).
pub(crate) fn reflect_charset(content_type: &str) -> Result<String, Thrown> {
    if releases::get().express_53 {
        Ok(express_content_type(&set_charset(content_type)?))
    } else {
        let formatted = content_type_105::set_charset(content_type, "utf-8")
            .map_err(|error| Thrown::exact_error(format!("TypeError: {}", error.0)))?;
        Ok(express_content_type(&formatted))
    }
}

/// The reply of a route with `@Res()`, once its handler settled (see the top).
pub(crate) fn finish(
    request: &RequestHead,
    input: &Request,
    mode: Mode,
    settled: Result<Value, Thrown>,
) -> Outgoing {
    let ended = input.ended();
    match settled {
        Ok(_) if mode == Mode::Owned => ended.unwrap_or_else(|| {
            thrown_reply(
                request,
                input,
                &Thrown::unsupported(
                    "a handler with `@Res()` that returns without sending a response (Node would leave the request open)"
                        .to_owned(),
                ),
            )
        }),
        Ok(value) => {
            let mut out = input.out();
            match nest_reply(&mut out, request, &value, None) {
                Ok(outgoing) => outgoing,
                Err(thrown) => thrown_reply(request, input, &thrown),
            }
        }
        // Nest's exception filter only ends a response that is sent already.
        Err(thrown) => match ended {
            Some(ended) => {
                dispatch::log_thrown(request, &thrown);
                ended
            }
            None => thrown_reply(request, input, &thrown),
        },
    }
}

/// `BaseExceptionFilter.catch()` on the response the handler may have changed.
fn thrown_reply(request: &RequestHead, input: &Request, thrown: &Thrown) -> Outgoing {
    dispatch::log_thrown(request, thrown);
    let (status, body) = thrown.reply();
    let mut out = input.out();
    match nest_reply(&mut out, request, &body, Some(status)) {
        Ok(outgoing) => outgoing,
        Err(_) => {
            let unsupported = Thrown::unsupported(
                "an exception reply that the response's headers make fail".to_owned(),
            );
            dispatch::log_thrown(request, &unsupported);
            let (status, body) = unsupported.reply();
            let mut out = Out {
                status,
                headers: crate::settings::init_headers()
                    .into_iter()
                    .map(|(name, value)| (name, vec![value]))
                    .collect(),
            };
            nest_reply(&mut out, request, &body, Some(status)).unwrap_or(Outgoing {
                status,
                headers: Vec::new(),
                body: Vec::new(),
            })
        }
    }
}

/// The request behind a response object of [`Request::response_object`].
fn target(res: &Value) -> Result<Arc<Request>, Thrown> {
    if let Value::Object(object) = res
        && let Some(request) = object.borrow().response_request()
    {
        return Ok(request);
    }
    Err(Thrown::unsupported("this response object".to_owned()))
}

fn headers_sent(what: &str) -> Thrown {
    Thrown::unsupported(format!(
        "{what} after the response was sent (Node throws `ERR_HTTP_HEADERS_SENT`)"
    ))
}

/// Runs `change` on the response's status and headers; the response must not be sent.
fn change(
    res: &Value,
    what: &str,
    change: impl FnOnce(&mut Out) -> Result<(), Thrown>,
) -> Result<Value, Thrown> {
    let request = target(res)?;
    if request.ended().is_some() {
        return Err(headers_sent(what));
    }
    let mut out = request.out();
    change(&mut out)?;
    request.keep(out);
    Ok(res.clone())
}

/// Sends the response: `send` builds it from the status and headers.
fn finish_with(
    res: &Value,
    what: &str,
    send: impl FnOnce(&mut Out, &RequestHead) -> Result<Outgoing, Thrown>,
) -> Result<Value, Thrown> {
    let request = target(res)?;
    if request.ended().is_some() {
        return Err(headers_sent(what));
    }
    let mut out = request.out();
    let changed = request.changed_head()?;
    let head = changed.as_ref().unwrap_or(request.head());
    let outgoing = send(&mut out, head)?;
    request.end(outgoing);
    Ok(res.clone())
}

/// A header value as Node writes it: `\t` and printable ASCII only here (Node throws
/// `ERR_INVALID_CHAR` for control characters and writes others as Latin-1 bytes).
fn header_value(value: &Value, name: &str) -> Result<String, Thrown> {
    if value.is_nullish() {
        return Err(Thrown::unsupported(format!(
            "`{name}` set to `undefined` or `null` (Node throws `ERR_HTTP_INVALID_HEADER_VALUE`)"
        )));
    }
    let text = value.to_js_string()?.to_string_lossy();
    if text.chars().any(|c| c != '\t' && !(' '..='~').contains(&c)) {
        return Err(Thrown::unsupported(format!(
            "a value of the `{name}` header with characters other than printable ASCII"
        )));
    }
    Ok(text)
}

/// `res.status(code)`
pub fn status(res: &Value, code: &Value) -> Result<Value, Thrown> {
    let shown = || {
        json::stringify(code)
            .ok()
            .flatten()
            .map_or("undefined".to_owned(), |s| s.to_string_lossy())
    };
    let Value::Number(n) = code else {
        return Err(Thrown::error(format!(
            "TypeError: Invalid status code: {}. Status code must be an integer.",
            shown()
        )));
    };
    if !n.is_finite() || n.fract() != 0.0 {
        return Err(Thrown::error(format!(
            "TypeError: Invalid status code: {}. Status code must be an integer.",
            shown()
        )));
    }
    if !(100.0..=999.0).contains(n) {
        return Err(Thrown::error(format!(
            "RangeError: Invalid status code: {}. Status code must be greater than 99 and less than 1000.",
            shown()
        )));
    }
    let request = target(res)?;
    request.set_status(*n as u16);
    Ok(res.clone())
}

/// `res.setHeader(name, value)` (Node) or `res.set(name, value)`/`res.header()`
/// (Express, `String(value)`) for a name other than `Content-Type`.
pub fn set_header(res: &Value, name: &str, value: &Value) -> Result<Value, Thrown> {
    let value = header_value(value, name)?;
    change(res, "setting a header", |out| {
        out.set_one(name, value);
        Ok(())
    })
}

/// `res.type(type)` or `res.set('Content-Type', type)`: `value` is what
/// `mime.contentType()` made of it.
pub fn content_type(res: &Value, value: &str) -> Result<Value, Thrown> {
    change(res, "setting a header", |out| {
        out.set_one("Content-Type", value.to_owned());
        Ok(())
    })
}

/// `res.cookie(name, value, options)`: `max_age` is `options.maxAge` (milliseconds),
/// `before` the `Domain`/`Path` attributes (and `Max-Age` before them), `after` the
/// flags after `Expires`.
pub fn cookie(
    res: &Value,
    name: &str,
    value: &Value,
    max_age: Option<f64>,
    before: &str,
    after: &str,
) -> Result<Value, Thrown> {
    let text = match value {
        Value::Object(_) | Value::Array(_) | Value::Null => {
            let json =
                json::stringify(value)?.map_or("undefined".to_owned(), |s| s.to_string_lossy());
            JsString::from(format!("j:{json}").as_str())
        }
        other => other.to_js_string()?,
    };
    let encoded = encode_uri_component(&text)?;
    let mut line = format!("{name}={encoded}");
    if let Some(max_age) = max_age {
        line.push_str(&format!(
            "; Max-Age={}",
            js::number::to_string((max_age / 1000.0).floor())
        ));
    }
    line.push_str(before);
    if let Some(max_age) = max_age {
        let now = match crate::pipeline::date_now() {
            Value::Number(now) => now,
            _ => 0.0,
        };
        line.push_str(&format!(
            "; Expires={}",
            js::date::utc_string(now + max_age)
        ));
    }
    line.push_str(after);
    append_cookie(res, &line)
}

/// `res.append('Set-Cookie', line)`: `res.clearCookie()` passes the whole line.
pub fn append_cookie(res: &Value, line: &str) -> Result<Value, Thrown> {
    change(res, "setting a cookie", |out| {
        let mut values = out.get("Set-Cookie").cloned().unwrap_or_default();
        values.push(line.to_owned());
        out.set("Set-Cookie", values);
        Ok(())
    })
}

/// `res.json(value)`
pub fn json(res: &Value, value: &Value) -> Result<Value, Thrown> {
    finish_with(res, "`res.json()`", |out, request| {
        json_reply(out, request, value)
    })
}

/// `res.send(value)`
pub fn send_body(res: &Value, value: &Value) -> Result<Value, Thrown> {
    finish_with(res, "`res.send()`", |out, request| {
        send_value(out, request, value)
    })
}

/// `res.end()` or `res.end(text)`
pub fn end_body(res: &Value, chunk: Option<&Value>) -> Result<Value, Thrown> {
    let request = target(res)?;
    if request.ended().is_some() {
        // Node ignores `end()` on a finished response; a chunk is an error event.
        return match chunk {
            None => Ok(res.clone()),
            Some(_) => Err(headers_sent("`res.end(chunk)`")),
        };
    }
    let bytes = match chunk {
        None | Some(Value::Undefined) => None,
        Some(Value::String(text)) => Some(text.to_utf8()),
        Some(_) => {
            return Err(Thrown::unsupported(
                "`res.end()` of a value that is no string".to_owned(),
            ));
        }
    };
    let outgoing = end(&request.out(), request.head(), bytes);
    request.end(outgoing);
    Ok(res.clone())
}

/// `res.sendStatus(status)`: `text` is `statuses.message[status] || String(status)`.
pub fn send_status(res: &Value, status: u16, text: &str) -> Result<Value, Thrown> {
    finish_with(res, "`res.sendStatus()`", |out, request| {
        out.status = status;
        out.set_one("Content-Type", TEXT_PLAIN.to_owned());
        send(out, request, Body::Text(JsString::from(text)))
    })
}

/// `res.redirect(status, url)`: `text` is `statuses.message[status]`.
pub fn redirect(res: &Value, status: u16, text: &str, url: &Value) -> Result<Value, Thrown> {
    let url = url.to_js_string()?.to_string_lossy();
    finish_with(res, "`res.redirect()`", |out, request| {
        let address = express::encode_url(&url);
        out.set_one("Location", address.clone());
        vary_accept(out);
        let body = match accepts_text_or_html(request) {
            Some(false) => {
                out.set_one("Content-Type", TEXT_PLAIN.to_owned());
                format!("{text}. Redirecting to {address}")
            }
            Some(true) => {
                out.set_one("Content-Type", express::TEXT_HTML.to_owned());
                let address = express::escape_html(&address);
                if releases::get().express_53 {
                    format!(
                        "<!DOCTYPE html><head><title>{text}</title></head><body><p>{text}. Redirecting to {address}</p></body>"
                    )
                } else {
                    format!("<p>{text}. Redirecting to {address}</p>")
                }
            }
            None => String::new(),
        };
        out.status = status;
        out.set_one("Content-Length", body.len().to_string());
        Ok(if request.method == "HEAD" {
            end(out, request, None)
        } else {
            end(out, request, Some(body.into_bytes()))
        })
    })
}

/// `vary(res, 'Accept')`
fn vary_accept(out: &mut Out) {
    let current = out
        .get("Vary")
        .map(|values| values.join(", "))
        .unwrap_or_default();
    if current == "*" {
        return;
    }
    let fields: Vec<&str> = current
        .split(',')
        .map(str::trim)
        .filter(|f| !f.is_empty())
        .collect();
    if fields.contains(&"*") {
        out.set_one("Vary", "*".to_owned());
        return;
    }
    if fields.iter().any(|f| f.eq_ignore_ascii_case("accept")) {
        out.set_one("Vary", current);
        return;
    }
    let value = if current.is_empty() {
        "Accept".to_owned()
    } else {
        format!("{current}, Accept")
    };
    out.set_one("Vary", value);
}

/// `req.accepts(['text', 'html'])` of `res.format()`: `Some(false)` for `text`,
/// `Some(true)` for `html`, `None` when the client accepts neither.
fn accepts_text_or_html(request: &RequestHead) -> Option<bool> {
    let accept = match request.header("accept") {
        Some(accept) if !accept.units().is_empty() => accept,
        _ => return Some(false),
    };
    let accept: Vec<char> = accept.to_string_lossy().chars().collect();
    let specs = parse_accept(&accept);
    let provided = [("text", "plain"), ("text", "html")];
    let mut priorities: Vec<Priority> = provided
        .iter()
        .enumerate()
        .map(|(index, provided)| {
            let mut best = Priority {
                o: -1.0,
                q: 0.0,
                s: 0,
                i: index,
            };
            for spec in &specs {
                if let Some(found) = specify(provided, spec, index)
                    && js_lt(
                        f64::from(best.s - found.s),
                        best.q - found.q,
                        best.o - found.o,
                    )
                {
                    best = found;
                }
            }
            best
        })
        .filter(|p| p.q > 0.0)
        .collect();
    priorities.sort_by(|a, b| {
        let order = [
            b.q - a.q,
            f64::from(b.s - a.s),
            a.o - b.o,
            a.i as f64 - b.i as f64,
        ];
        let first = order
            .into_iter()
            .find(|d| *d != 0.0 && !d.is_nan())
            .unwrap_or(0.0);
        first.partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal)
    });
    priorities.first().map(|p| p.i == 1)
}

/// `(a || b || c) < 0` for JavaScript numbers.
fn js_lt(a: f64, b: f64, c: f64) -> bool {
    let truthy = |x: f64| x != 0.0 && !x.is_nan();
    let value = if truthy(a) {
        a
    } else if truthy(b) {
        b
    } else {
        c
    };
    value < 0.0
}

struct Spec {
    kind: String,
    subtype: String,
    params: Vec<(String, String)>,
    q: f64,
    i: usize,
}

#[derive(Clone, Copy)]
struct Priority {
    o: f64,
    q: f64,
    s: i32,
    i: usize,
}

/// negotiator's `specify(type, spec, index)` for a provided type without parameters.
fn specify(provided: &(&str, &str), spec: &Spec, index: usize) -> Option<Priority> {
    let mut s = 0;
    if spec.kind.to_lowercase() == provided.0 {
        s |= 4;
    } else if spec.kind != "*" {
        return None;
    }
    if spec.subtype.to_lowercase() == provided.1 {
        s |= 2;
    } else if spec.subtype != "*" {
        return None;
    }
    if !spec.params.is_empty() {
        if spec
            .params
            .iter()
            .all(|(_, v)| v == "*" || v.to_lowercase().is_empty())
        {
            s |= 1;
        } else {
            return None;
        }
    }
    Some(Priority {
        o: spec.i as f64,
        q: spec.q,
        s,
        i: index,
    })
}

/// negotiator's `parseAccept` (over `content-type`'s `parse` with `comma: true`).
fn parse_accept(header: &[char]) -> Vec<Spec> {
    let mut specs = Vec::new();
    let mut index = 0;
    let mut position = 0;
    while index < header.len() {
        let start = skip_ows(header, index);
        let parsed = parse_content_type(header, start, Some(','));
        index = parsed.index + 1;
        let i = position;
        position += 1;
        // The type as written (its length is that of the lower-cased one).
        let kind: String = header[start..start + parsed.kind.chars().count()]
            .iter()
            .collect();
        let Some(slash) = kind.find('/') else {
            continue;
        };
        let mut params = parsed.params;
        let q = match params.iter().position(|(k, _)| k == "q") {
            Some(at) => {
                let (_, value) = params.remove(at);
                if value.is_empty() {
                    1.0
                } else {
                    parse_float(&value)
                }
            }
            None => 1.0,
        };
        specs.push(Spec {
            kind: kind[..slash].to_owned(),
            subtype: kind[slash + 1..].to_owned(),
            params,
            q,
            i,
        });
    }
    specs
}

/// JavaScript's `parseFloat`.
fn parse_float(text: &str) -> f64 {
    let units: Vec<u16> = text.encode_utf16().collect();
    let trimmed = String::from_utf16_lossy(js::number::trim_start(&units));
    for word in ["Infinity", "+Infinity", "-Infinity"] {
        if trimmed.starts_with(word) {
            return if word.starts_with('-') {
                f64::NEG_INFINITY
            } else {
                f64::INFINITY
            };
        }
    }
    let bytes = trimmed.as_bytes();
    let mut end = 0;
    if matches!(bytes.first(), Some(b'+' | b'-')) {
        end = 1;
    }
    let digits_start = end;
    while bytes.get(end).is_some_and(u8::is_ascii_digit) {
        end += 1;
    }
    let mut mantissa = end > digits_start;
    if bytes.get(end) == Some(&b'.') {
        let mut after = end + 1;
        while bytes.get(after).is_some_and(u8::is_ascii_digit) {
            after += 1;
        }
        if after > end + 1 || mantissa {
            mantissa = true;
            end = after;
        }
    }
    if !mantissa {
        return f64::NAN;
    }
    if matches!(bytes.get(end), Some(b'e' | b'E')) {
        let mut after = end + 1;
        if matches!(bytes.get(after), Some(b'+' | b'-')) {
            after += 1;
        }
        let digits = after;
        while bytes.get(after).is_some_and(u8::is_ascii_digit) {
            after += 1;
        }
        if after > digits {
            end = after;
        }
    }
    trimmed[..end].parse().unwrap_or(f64::NAN)
}

struct ParsedType {
    kind: String,
    params: Vec<(String, String)>,
    index: usize,
}

fn skip_ows(text: &[char], mut index: usize) -> usize {
    while index < text.len() && matches!(text[index], ' ' | '\t') {
        index += 1;
    }
    index
}

fn trailing_ows(text: &[char], start: usize, mut end: usize) -> usize {
    while end > start && matches!(text[end - 1], ' ' | '\t') {
        end -= 1;
    }
    end
}

fn skip_value(text: &[char], mut index: usize, stop: Option<char>) -> usize {
    while index < text.len() && text[index] != ';' && Some(text[index]) != stop {
        index += 1;
    }
    index
}

/// `parse(header, { start, comma })` of `content-type` 2.1: never fails.
fn parse_content_type(text: &[char], start: usize, stop: Option<char>) -> ParsedType {
    let len = text.len();
    let mut index = skip_ows(text, start);
    let value_start = index;
    index = skip_value(text, index, stop);
    let value_end = trailing_ows(text, value_start, index);
    let kind: String = text[value_start..value_end]
        .iter()
        .collect::<String>()
        .to_lowercase();
    let mut params: Vec<(String, String)> = Vec::new();
    let mut put = |key: String, value: String| {
        if !params.iter().any(|(k, _)| *k == key) {
            params.push((key, value));
        }
    };
    'parameter: while index < len {
        if Some(text[index]) == stop {
            break;
        }
        index = skip_ows(text, index + 1);
        let key_start = index;
        while index < len {
            let c = text[index];
            if Some(c) == stop {
                break 'parameter;
            }
            if c == ';' {
                continue 'parameter;
            }
            if c == '=' {
                let key_end = trailing_ows(text, key_start, index);
                let key = text[key_start..key_end]
                    .iter()
                    .collect::<String>()
                    .to_lowercase();
                index = skip_ows(text, index + 1);
                if index < len && text[index] == '"' {
                    index += 1;
                    let mut value = String::new();
                    while index < len {
                        let c = text[index];
                        index += 1;
                        if c == '"' {
                            index = skip_value(text, index, stop);
                            put(key, value);
                            break;
                        }
                        if c == '\\' && index < len {
                            value.push(text[index]);
                            index += 1;
                            continue;
                        }
                        value.push(c);
                    }
                    continue 'parameter;
                }
                let value_start = index;
                index = skip_value(text, index, stop);
                let value_end = trailing_ows(text, value_start, index);
                put(key, text[value_start..value_end].iter().collect());
                continue 'parameter;
            }
            index += 1;
        }
    }
    ParsedType {
        kind,
        params,
        index,
    }
}

fn is_token(text: &str) -> bool {
    !text.is_empty()
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "!#$%&'*+.^_`|~-".contains(c))
}

/// `setCharset(type, 'utf-8')` of Express: `content-type`'s `parse`, then `format`.
fn set_charset(content_type: &str) -> Result<String, Thrown> {
    if content_type.is_empty() {
        return Ok(String::new());
    }
    let text: Vec<char> = content_type.chars().collect();
    let parsed = parse_content_type(&text, 0, None);
    let mut params = parsed.params;
    match params.iter_mut().find(|(k, _)| k == "charset") {
        Some(slot) => slot.1 = "utf-8".to_owned(),
        None => params.push(("charset".to_owned(), "utf-8".to_owned())),
    }
    let valid_type = parsed
        .kind
        .split_once('/')
        .is_some_and(|(a, b)| is_token(a) && is_token(b));
    if !valid_type {
        return Err(Thrown::error(format!(
            "TypeError: Invalid type: {}",
            parsed.kind
        )));
    }
    let mut out = parsed.kind;
    for (key, value) in params {
        if !is_token(&key) {
            return Err(Thrown::error(format!(
                "TypeError: Invalid parameter name: {key}"
            )));
        }
        let quoted = if is_token(&value) {
            value
        } else if value
            .chars()
            .all(|c| c == '\t' || (' '..='~').contains(&c) || ('\u{80}'..='\u{ff}').contains(&c))
        {
            format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\""))
        } else {
            return Err(Thrown::error(format!(
                "TypeError: Invalid parameter value: {value}"
            )));
        };
        out.push_str(&format!("; {key}={quoted}"));
    }
    Ok(out)
}

/// express 5.2.1's `res.send()` of a string: `if (typeof type === 'string')
/// this.set('Content-Type', setCharset(type, 'utf-8'))`, with content-type 1.0.5, whose
/// `TypeError` leaves `res.send()`.
fn set_charset_521(out: &mut Out) -> Result<(), Thrown> {
    if let Some(given) = out.get_one("Content-Type") {
        let formatted = content_type_105::set_charset(&given, "utf-8")
            .map_err(|error| Thrown::exact_error(format!("TypeError: {}", error.0)))?;
        out.set_one("Content-Type", express_content_type(&formatted));
    }
    Ok(())
}

/// `res.set('Content-Type', value)` applies `mime.contentType(value)`: a value that
/// already names a charset stays; `setCharset()` always names one, and only its
/// empty result is no type (`false`).
fn express_content_type(value: &str) -> String {
    if value.is_empty() {
        "false".to_owned()
    } else {
        value.to_owned()
    }
}

/// `encodeURIComponent` (the `cookie` package's default `encode`).
fn encode_uri_component(text: &JsString) -> Result<String, Thrown> {
    let units = text.units();
    let mut out = String::new();
    let mut i = 0;
    while i < units.len() {
        let unit = units[i];
        let c = match unit {
            0xD800..=0xDBFF
                if units
                    .get(i + 1)
                    .is_some_and(|u| (0xDC00..=0xDFFF).contains(u)) =>
            {
                let high = u32::from(unit - 0xD800);
                let low = u32::from(units[i + 1] - 0xDC00);
                i += 1;
                char::from_u32(0x10000 + (high << 10) + low)
            }
            0xD800..=0xDFFF => None,
            _ => char::from_u32(u32::from(unit)),
        };
        let Some(c) = c else {
            return Err(Thrown::error("URIError: URI malformed".to_owned()));
        };
        if c.is_ascii_alphanumeric() || "-_.!~*'()".contains(c) {
            out.push(c);
        } else {
            let mut buffer = [0u8; 4];
            for byte in c.encode_utf8(&mut buffer).bytes() {
                out.push_str(&format!("%{byte:02X}"));
            }
        }
        i += 1;
    }
    Ok(out)
}

/// The object `@Res()` gives the handler.
pub(crate) fn object(request: Arc<Request>) -> Value {
    Value::from_object(Object::response(request))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// U2: `ExpressAdapter.reply()`'s check of a `Content-Type` set before it, per
    /// installed `@nestjs/platform-express` (12.2.0+, 12.1.2-12.1.3, before 12.1.2), and
    /// the type `res.json()` then sends per installed express.
    #[test]
    fn content_type_check_follows_the_installed_release() {
        use releases::{Releases, with};
        let error = Value::object(vec![("statusCode", Value::Number(400.0))]);
        let custom = Value::object(vec![("custom", Value::Number(1.0))]);
        let text = Value::str("plain");
        let check = |content_type: &str, body: &Value, status: Option<u16>| {
            content_type_mismatch(content_type, body, status).unwrap()
        };
        // `isJsonContentType` of the media type, and an object body with a status >= 400.
        assert!(!check("application/problem+json", &error, Some(400)));
        assert!(!check("Application/JSON", &error, Some(400)));
        assert!(!check(" application/vnd.api+json ; x=1", &error, Some(400)));
        assert!(check("text/json", &error, Some(400)));
        assert!(check("text/plain", &custom, Some(404)));
        assert!(!check("text/plain", &custom, Some(302)));
        assert!(!check("text/plain", &custom, None));
        assert!(!check("text/plain", &text, Some(404)));
        let mid = Releases {
            object_body_warning: false,
            ..Releases::LATEST
        };
        with(mid, || {
            assert!(!check("text/plain", &custom, Some(404)));
            assert!(check("text/plain", &error, Some(400)));
            assert!(!check("application/problem+json", &error, Some(400)));
        });
        let old = Releases {
            json_content_type: false,
            object_body_warning: false,
            ..Releases::LATEST
        };
        with(old, || {
            assert!(check("application/problem+json", &error, Some(400)));
            assert!(check("Application/JSON", &error, Some(400)));
            assert!(check(" application/json", &error, Some(400)));
            assert!(!check(
                "application/json; charset=latin1",
                &error,
                Some(400)
            ));
            assert!(!check("application/jsonx", &error, Some(400)));
            assert!(!check("text/plain", &custom, Some(404)));
        });
        // The type kept: its charset reflected as each express does.
        let params = "application/problem+json; b=1; a=2";
        assert_eq!(
            reflect_charset(params).unwrap(),
            "application/problem+json; b=1; a=2; charset=utf-8"
        );
        let express_521 = Releases {
            express_53: false,
            ..Releases::LATEST
        };
        assert_eq!(
            with(express_521, || reflect_charset(params)).unwrap(),
            "application/problem+json; a=2; b=1; charset=utf-8"
        );
    }

    fn head(method: &str, accept: Option<&str>) -> RequestHead {
        RequestHead {
            method: method.into(),
            original_url: "/".into(),
            headers: accept
                .map(|a| vec![("accept".to_owned(), JsString::from(a))])
                .unwrap_or_default(),
            remote_address: None,
            absolute: None,
        }
    }

    #[test]
    fn redirect_bodies_follow_the_accept_header() {
        assert_eq!(accepts_text_or_html(&head("GET", None)), Some(false));
        assert_eq!(
            accepts_text_or_html(&head("GET", Some("text/html"))),
            Some(true)
        );
        assert_eq!(
            accepts_text_or_html(&head(
                "GET",
                Some("text/html,application/xhtml+xml,*/*;q=0.8")
            )),
            Some(true)
        );
        assert_eq!(
            accepts_text_or_html(&head("GET", Some("application/json"))),
            None
        );
        assert_eq!(accepts_text_or_html(&head("GET", Some("*/*"))), Some(false));
        assert_eq!(
            accepts_text_or_html(&head("GET", Some("text/*;q=0.5, text/html;q=0.4"))),
            Some(false)
        );
        assert_eq!(
            accepts_text_or_html(&head("GET", Some("text/plain;q=0, text/*"))),
            Some(true)
        );
    }

    #[test]
    fn charsets_are_set_like_express() {
        assert_eq!(
            set_charset("text/plain").unwrap(),
            "text/plain; charset=utf-8"
        );
        assert_eq!(
            set_charset("Text/Plain; Charset=latin1; a=\"x y\"").unwrap(),
            "text/plain; charset=utf-8; a=\"x y\""
        );
        assert!(set_charset("nonsense").is_err());
        assert_eq!(parse_float(" 0.5x"), 0.5);
        assert!(parse_float("x").is_nan());
    }

    const EXPRESS_521: releases::Releases = releases::Releases {
        express_53: false,
        ..releases::Releases::LATEST
    };

    /// `res.send(body)` on a response with `headers`: the headers sent, or the error.
    fn sent(headers: &[(&str, &str)], body: Body) -> Result<Vec<(String, String)>, String> {
        let mut out = Out {
            status: 200,
            headers: headers
                .iter()
                .map(|(n, v)| ((*n).to_owned(), vec![(*v).to_owned()]))
                .collect(),
        };
        match send(&mut out, &head("GET", None), body) {
            Ok(outgoing) => Ok(outgoing.headers),
            Err(Thrown::Error(error)) => {
                assert!(error.is_exact(), "{}", error.text());
                Err(error.text().to_owned())
            }
            Err(other) => panic!("{other:?}"),
        }
    }

    fn header(headers: &[(String, String)], name: &str) -> Option<String> {
        headers
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.clone())
    }

    #[test]
    fn express_521_formats_the_charset_with_content_type_105() {
        let text = || Body::Text(JsString::from("x"));
        let csv = [("Content-Type", "text/csv; header=present")];
        let ours = releases::with(EXPRESS_521, || sent(&csv, text())).unwrap();
        assert_eq!(
            header(&ours, "content-type").unwrap(),
            "text/csv; charset=utf-8; header=present"
        );
        let newest = sent(&csv, text()).unwrap();
        assert_eq!(
            header(&newest, "content-type").unwrap(),
            "text/csv; header=present; charset=utf-8"
        );
        // content-type 1.0.5 throws where 2.x quotes.
        let odd = [("Content-Type", "text/plain; a=b?c")];
        assert_eq!(
            releases::with(EXPRESS_521, || sent(&odd, text())),
            Err("TypeError: invalid parameter format".to_owned())
        );
        assert_eq!(
            header(&sent(&odd, text()).unwrap(), "content-type").unwrap(),
            "text/plain; a=\"b?c\"; charset=utf-8"
        );
        // No type: `this.type('html')` in both.
        let html = releases::with(EXPRESS_521, || sent(&[], text())).unwrap();
        assert_eq!(header(&html, "content-type").unwrap(), express::TEXT_HTML);
    }

    #[test]
    fn express_521_reflects_the_charset_for_null_and_keeps_length_beside_transfer_encoding() {
        let typed = [("Content-Type", "text/plain; a=b")];
        let ours = releases::with(EXPRESS_521, || sent(&typed, Body::Null)).unwrap();
        assert_eq!(
            header(&ours, "content-type").unwrap(),
            "text/plain; a=b; charset=utf-8"
        );
        let newest = sent(&typed, Body::Null).unwrap();
        assert_eq!(header(&newest, "content-type").unwrap(), "text/plain; a=b");
        let chunked = [("Transfer-Encoding", "chunked")];
        let text = || Body::Text(JsString::from("abc"));
        let ours = releases::with(EXPRESS_521, || sent(&chunked, text())).unwrap();
        assert_eq!(header(&ours, "content-length").as_deref(), Some("3"));
        assert_eq!(
            header(&sent(&chunked, text()).unwrap(), "content-length"),
            None
        );
    }
}
