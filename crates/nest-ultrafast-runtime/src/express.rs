//! Express 5 `res.send` semantics: the exact headers, weak ETag, request freshness
//! (`304 Not Modified`) and `HEAD` handling that a Nest app on Express produces, plus
//! the request head as Node's `http` module presents it.

use base64::{Engine, engine::general_purpose::STANDARD};
use sha1::{Digest, Sha1};

use crate::js::JsString;

pub const TEXT_HTML: &str = "text/html; charset=utf-8";
pub const APPLICATION_JSON: &str = "application/json; charset=utf-8";

/// The request line and headers.
#[derive(Clone, Debug, Default)]
pub struct RequestHead {
    pub method: String,
    /// `req.originalUrl`: the raw request target, path and query string.
    pub original_url: String,
    /// Every header line in arrival order: lower-case name, value read as Latin-1.
    pub headers: Vec<(String, JsString)>,
    /// `req.socket.remoteAddress` as Node writes it (`::ffff:127.0.0.1` for an IPv4
    /// client of a dual-stack server).
    pub remote_address: Option<String>,
    /// The scheme and authority of an absolute-form request target
    /// (`GET http://host/path`, the form proxies send), as hyper parsed them; `None` for
    /// the usual origin-form (`GET /path`). `original_url` holds the path and query only.
    pub absolute: Option<(String, String)>,
}

/// How Node's `IncomingMessage` combines a repeated header in `req.headers`.
enum Merge {
    FirstWins,
    Comma,
    Semicolon,
    Array,
}

fn merge_rule(name: &str) -> Merge {
    match name {
        "age"
        | "host"
        | "from"
        | "etag"
        | "server"
        | "referer"
        | "expires"
        | "location"
        | "user-agent"
        | "retry-after"
        | "content-type"
        | "max-forwards"
        | "authorization"
        | "last-modified"
        | "content-length"
        | "if-modified-since"
        | "proxy-authorization"
        | "if-unmodified-since" => Merge::FirstWins,
        "cookie" => Merge::Semicolon,
        "set-cookie" => Merge::Array,
        _ => Merge::Comma,
    }
}

/// One entry of `req.headers`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HeaderValue {
    One(JsString),
    /// `set-cookie` only.
    Many(Vec<JsString>),
}

impl RequestHead {
    /// `req.headers`: names in first-arrival order, repeated headers combined as Node does.
    pub fn header_entries(&self) -> Vec<(String, HeaderValue)> {
        let mut entries: Vec<(String, HeaderValue)> = Vec::new();
        for (name, value) in &self.headers {
            let existing = entries.iter_mut().find(|(n, _)| n == name);
            match (existing, merge_rule(name)) {
                (None, Merge::Array) => {
                    entries.push((name.clone(), HeaderValue::Many(vec![value.clone()])))
                }
                (None, _) => entries.push((name.clone(), HeaderValue::One(value.clone()))),
                (Some((_, HeaderValue::Many(values))), _) => values.push(value.clone()),
                (Some(_), Merge::FirstWins | Merge::Array) => {}
                (Some((_, HeaderValue::One(joined))), Merge::Comma) => {
                    joined.push_str(", ");
                    joined.push_js(value);
                }
                (Some((_, HeaderValue::One(joined))), Merge::Semicolon) => {
                    joined.push_str("; ");
                    joined.push_js(value);
                }
            }
        }
        entries
    }

    /// `req.headers[name]` for a lower-case name, if it is a single string.
    pub fn header(&self, name: &str) -> Option<JsString> {
        self.header_entries()
            .into_iter()
            .find(|(n, _)| n == name)
            .and_then(|(_, value)| match value {
                HeaderValue::One(value) => Some(value),
                HeaderValue::Many(_) => None,
            })
    }

    fn header_text(&self, name: &str) -> Option<String> {
        self.header(name).map(|value| value.to_string_lossy())
    }

    /// `req.path`
    pub fn path(&self) -> &str {
        self.original_url
            .split_once('?')
            .map_or(self.original_url.as_str(), |(path, _)| path)
    }

    /// The query string after the first `?`, if there is one.
    pub fn query_string(&self) -> Option<&str> {
        self.original_url.split_once('?').map(|(_, query)| query)
    }
}

/// A body plus the `Content-Type` that `res.send`/`res.json` sets for it.
#[derive(Debug)]
pub struct Payload {
    pub content_type: std::borrow::Cow<'static, str>,
    pub body: Vec<u8>,
}

/// The response, ready to write.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outgoing {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Outgoing {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }
}

/// Response headers in the order they were set; `set` replaces case-insensitively,
/// as `res.setHeader` does.
pub(crate) struct Headers(pub(crate) Vec<(String, String)>);

impl Headers {
    pub(crate) fn set(&mut self, name: &str, value: String) {
        match self
            .0
            .iter_mut()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
        {
            Some(slot) => *slot = (name.to_owned(), value),
            None => self.0.push((name.to_owned(), value)),
        }
    }

    pub(crate) fn get(&self, name: &str) -> Option<&str> {
        self.0
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    pub(crate) fn remove(&mut self, name: &str) {
        self.0.retain(|(n, _)| !n.eq_ignore_ascii_case(name));
    }
}

/// Express's `finalhandler` 2 for a request no layer answered: a 404 HTML page with
/// `Cannot <METHOD> <pathname>` (the path percent-encoded with `encodeurl` and
/// HTML-escaped), its security headers, and no body for `HEAD`. Its `send()` works on
/// the response the application's middleware left: it removes `Content-Encoding`,
/// `Content-Language` and `Content-Range`, and `setHeader()` replaces a header of the
/// same name in place (a `Content-Type` set before is replaced, not repeated).
pub fn final_handler_not_found(request: &RequestHead) -> Outgoing {
    let pathname = request.path().split('#').next().unwrap_or("");
    let message = format!("Cannot {} {}", request.method, encode_url(pathname));
    let escaped = escape_html(&message)
        .replace('\n', "<br>")
        .replace("  ", " &nbsp;");
    let body = format!(
        "<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n<title>Error</title>\n</head>\n<body>\n<pre>{escaped}</pre>\n</body>\n</html>\n"
    );
    let mut headers = Headers(crate::settings::init_headers());
    for name in ["Content-Encoding", "Content-Language", "Content-Range"] {
        headers.remove(name);
    }
    headers.set("Content-Security-Policy", "default-src 'none'".to_owned());
    headers.set("X-Content-Type-Options", "nosniff".to_owned());
    headers.set("Content-Type", "text/html; charset=utf-8".to_owned());
    headers.set("Content-Length", body.len().to_string());
    Outgoing {
        status: 404,
        headers: headers.0,
        body: if request.method == "HEAD" {
            Vec::new()
        } else {
            body.into_bytes()
        },
    }
}

/// `encodeurl`: characters outside its allowed set percent-encoded as UTF-8, `%` kept
/// when a valid escape follows.
pub(crate) fn encode_url(url: &str) -> String {
    let bytes = url.as_bytes();
    let mut out = String::with_capacity(url.len());
    for (i, c) in url.char_indices() {
        let allowed = matches!(c, '\x21' | '\x23'..='\x3B' | '\x3D' | '\x3F'..='\x5F' | '\x61'..='\x7A' | '\x7C' | '\x7E');
        let escape_start = c == '%'
            && bytes.get(i + 1).is_some_and(u8::is_ascii_hexdigit)
            && bytes.get(i + 2).is_some_and(u8::is_ascii_hexdigit);
        if allowed && (c != '%' || escape_start) {
            out.push(c);
        } else {
            let mut buffer = [0u8; 4];
            for byte in c.encode_utf8(&mut buffer).bytes() {
                out.push_str(&format!("%{byte:02X}"));
            }
        }
    }
    out
}

/// `escape-html`: `"`, `&`, `'`, `<` and `>`.
pub(crate) fn escape_html(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '"' => out.push_str("&quot;"),
            '&' => out.push_str("&amp;"),
            '\'' => out.push_str("&#39;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            c => out.push(c),
        }
    }
    out
}

/// `res.status(status)`, the `res.setHeader(name, value)` calls made before the reply
/// (Nest's `@Header()`), then `res.send(payload)` in Express 5. A `None` payload is
/// `res.send()` with no body, which Nest uses for `null` and `undefined`.
pub fn send(
    request: &RequestHead,
    status: u16,
    preset: &[(String, String)],
    payload: Option<Payload>,
) -> Outgoing {
    // `expressInit` sets X-Powered-By before any route runs.
    let mut headers = Headers(crate::settings::init_headers());
    for (name, value) in preset {
        headers.set(name, value.clone());
    }
    let mut status = status;
    let mut body = Vec::new();
    if let Some(payload) = payload {
        headers.set("Content-Type", payload.content_type.into_owned());
        headers.set("Content-Length", payload.body.len().to_string());
        // `res.send` generates an ETag only if no one set one (and the `etag` setting
        // has a generator).
        if headers.get("ETag").is_none() {
            match crate::settings::etag() {
                crate::settings::Etag::Weak => headers.set("ETag", weak_etag(&payload.body)),
                crate::settings::Etag::Strong => {
                    headers.set("ETag", weak_etag(&payload.body)[2..].to_owned());
                }
                crate::settings::Etag::Off => {}
            }
        }
        body = payload.body;
    }

    if is_fresh(request, status, headers.get("ETag")) {
        status = 304;
    }
    if status == 204 || status == 304 {
        headers.remove("Content-Type");
        headers.remove("Content-Length");
        headers.remove("Transfer-Encoding");
        body.clear();
    }
    if status == 205 {
        headers.set("Content-Length", "0".to_owned());
        body.clear();
    }
    let head = request.method == "HEAD";
    if head {
        body.clear();
    }
    // Node's `res.end()` without a length: `Content-Length: 0`, unless the response
    // cannot have a body (HEAD, 1xx, 204, 304).
    let can_have_body = !head && status != 204 && status != 304 && status >= 200;
    if headers.get("Content-Length").is_none() && can_have_body {
        headers.set("Content-Length", "0".to_owned());
    }
    Outgoing {
        status,
        headers: headers.0,
        body,
    }
}

/// The `etag` package (`weak: true`) as Express's default `etag fn` uses it.
pub fn weak_etag(body: &[u8]) -> String {
    if body.is_empty() {
        return "W/\"0-2jmj7l5rSw0yVb/vlWAYkK/YBwk\"".to_owned();
    }
    let hash = STANDARD.encode(Sha1::digest(body));
    format!("W/\"{:x}-{}\"", body.len(), &hash[..27])
}

/// `req.fresh` (Express) over the `fresh` package. The responses here carry no
/// `Last-Modified`, so a present `If-Modified-Since` always makes the request stale.
fn is_fresh(request: &RequestHead, status: u16, etag: Option<&str>) -> bool {
    if request.method != "GET" && request.method != "HEAD" {
        return false;
    }
    if !((200..300).contains(&status) || status == 304) {
        return false;
    }
    let modified_since = request
        .header_text("if-modified-since")
        .filter(|v| !v.is_empty());
    let none_match = request
        .header_text("if-none-match")
        .filter(|v| !v.is_empty());
    if modified_since.is_none() && none_match.is_none() {
        return false;
    }
    if request
        .header_text("cache-control")
        .is_some_and(|value| has_no_cache(&value))
    {
        return false;
    }
    if let Some(none_match) = none_match {
        if none_match == "*" {
            return true;
        }
        let Some(etag) = etag else {
            return false;
        };
        let matched = token_list(&none_match)
            .any(|tag| tag == etag || format!("W/{etag}") == tag || format!("W/{tag}") == etag);
        if !matched {
            return false;
        }
    }
    modified_since.is_none()
}

/// `/(?:^|,)\s*?no-cache\s*?(?:,|$)/`
fn has_no_cache(cache_control: &str) -> bool {
    cache_control
        .split(',')
        .any(|directive| directive.trim() == "no-cache")
}

/// The `fresh` package (2.0.0) for a response with these validators: `Ok(true)` when
/// the client's copy is current. `If-None-Match` decides alone when it is present;
/// otherwise `If-Modified-Since` against `Last-Modified`. `Err` carries a date that
/// [`js::date::parse`](crate::js::date::parse) cannot read the way V8 would.
pub fn fresh(
    request: &RequestHead,
    etag: Option<&str>,
    last_modified: Option<&str>,
) -> Result<bool, String> {
    let modified_since = request
        .header_text("if-modified-since")
        .filter(|v| !v.is_empty());
    let none_match = request
        .header_text("if-none-match")
        .filter(|v| !v.is_empty());
    if modified_since.is_none() && none_match.is_none() {
        return Ok(false);
    }
    if request
        .header_text("cache-control")
        .is_some_and(|value| has_no_cache(&value))
    {
        return Ok(false);
    }
    if let Some(none_match) = none_match {
        if none_match == "*" {
            return Ok(true);
        }
        let Some(etag) = etag else {
            return Ok(false);
        };
        return Ok(fresh_token_list(&none_match)
            .iter()
            .any(|tag| tag == etag || format!("W/{etag}") == *tag || format!("W/{tag}") == etag));
    }
    if let Some(modified_since) = modified_since {
        let Some(last_modified) = last_modified else {
            return Ok(false);
        };
        let modified = http_date(last_modified)?;
        let since = http_date(&modified_since)?;
        // `!(modified <= since)`: a `NaN` on either side is stale.
        if modified
            .partial_cmp(&since)
            .is_none_or(|order| order.is_gt())
        {
            return Ok(false);
        }
    }
    Ok(true)
}

/// `parseHttpDate` of `fresh` and `send`: `Date.parse(date)`, `NaN` when invalid.
pub fn http_date(text: &str) -> Result<f64, String> {
    match crate::js::date::parse(text) {
        crate::js::date::DateParse::Time(time) => Ok(time),
        crate::js::date::DateParse::Invalid => Ok(f64::NAN),
        crate::js::date::DateParse::Unsupported => Err(format!("the date {text:?}")),
    }
}

/// `parseTokenList` of `fresh` 2.0.0: split at commas, spaces before a token skipped;
/// empty tokens are kept.
fn fresh_token_list(value: &str) -> Vec<String> {
    let units: Vec<char> = value.chars().collect();
    let (mut start, mut end) = (0, 0);
    let mut list = Vec::new();
    for (i, c) in units.iter().enumerate() {
        match c {
            ' ' => {
                if start == end {
                    start = i + 1;
                    end = i + 1;
                }
            }
            ',' => {
                list.push(units[start..end].iter().collect());
                start = i + 1;
                end = i + 1;
            }
            _ => end = i + 1,
        }
    }
    list.push(units[start..end].iter().collect());
    list
}

/// `setCharset(type, 'utf-8')` as `res.send` applies it to a string body: the media
/// type lower-cased, its parameters kept, `charset` replaced.
pub fn with_utf8_charset(content_type: &str) -> String {
    let mut parts = content_type.split(';');
    let media = parts.next().unwrap_or("").trim().to_ascii_lowercase();
    let mut out = media;
    for parameter in parts {
        let parameter = parameter.trim();
        let name = parameter.split('=').next().unwrap_or("").trim();
        if parameter.is_empty() || name.eq_ignore_ascii_case("charset") {
            continue;
        }
        out.push_str("; ");
        out.push_str(parameter);
    }
    out.push_str("; charset=utf-8");
    out
}

/// `parseTokenList` from `fresh`: tokens separated by spaces and commas.
fn token_list(value: &str) -> impl Iterator<Item = &str> {
    value.split([' ', ',']).filter(|token| !token.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn get(headers: &[(&str, &str)]) -> RequestHead {
        RequestHead {
            method: "GET".into(),
            original_url: "/".into(),
            headers: headers
                .iter()
                .map(|(k, v)| (k.to_string(), JsString::from(*v)))
                .collect(),
            remote_address: None,
            absolute: None,
        }
    }

    fn hello() -> Option<Payload> {
        Some(Payload {
            content_type: TEXT_HTML.into(),
            body: b"Hello World!".to_vec(),
        })
    }

    #[test]
    fn etag_matches_express_for_hello_world() {
        assert_eq!(
            weak_etag(b"Hello World!"),
            "W/\"c-Lve95gjOVATpfV8EL5X4nxwjKHE\""
        );
        assert_eq!(weak_etag(b""), "W/\"0-2jmj7l5rSw0yVb/vlWAYkK/YBwk\"");
    }

    #[test]
    fn plain_get_sends_express_headers() {
        let out = send(&get(&[]), 200, &[], hello());
        assert_eq!(out.status, 200);
        assert_eq!(out.header("x-powered-by"), Some("Express"));
        assert_eq!(out.header("content-type"), Some(TEXT_HTML));
        assert_eq!(out.header("content-length"), Some("12"));
        assert_eq!(out.body, b"Hello World!");
    }

    #[test]
    fn matching_if_none_match_is_304_without_entity_headers() {
        let etag = weak_etag(b"Hello World!");
        let out = send(&get(&[("if-none-match", &etag)]), 200, &[], hello());
        assert_eq!(out.status, 304);
        assert_eq!(out.header("content-type"), None);
        assert_eq!(out.header("content-length"), None);
        assert_eq!(out.header("etag"), Some(etag.as_str()));
        assert!(out.body.is_empty());
    }

    #[test]
    fn freshness_rules() {
        let etag = weak_etag(b"Hello World!");
        let status = |headers: &[(&str, &str)]| send(&get(headers), 200, &[], hello()).status;
        assert_eq!(status(&[("if-none-match", "*")]), 304);
        assert_eq!(status(&[("if-none-match", "\"other\"")]), 200);
        assert_eq!(status(&[("if-none-match", &format!("\"a\", {etag}"))]), 304);
        assert_eq!(
            status(&[("if-none-match", "\"a\""), ("if-none-match", &etag)]),
            304
        );
        assert_eq!(
            status(&[("if-none-match", &etag), ("cache-control", "no-cache")]),
            200
        );
        assert_eq!(
            status(&[
                ("if-none-match", &etag),
                ("if-modified-since", "Thu, 01 Jan 2026 00:00:00 GMT")
            ]),
            200
        );
    }

    #[test]
    fn only_get_and_head_and_2xx_can_be_fresh() {
        let etag = weak_etag(b"Hello World!");
        let mut post = get(&[("if-none-match", &etag)]);
        post.method = "POST".into();
        assert_eq!(send(&post, 201, &[], hello()).status, 201);
        assert_eq!(
            send(&get(&[("if-none-match", &etag)]), 404, &[], hello()).status,
            404
        );
    }

    #[test]
    fn head_keeps_headers_and_drops_body() {
        let mut head = get(&[]);
        head.method = "HEAD".into();
        let out = send(&head, 200, &[], hello());
        assert_eq!(out.header("content-length"), Some("12"));
        assert!(out.body.is_empty());
    }

    #[test]
    fn empty_send_and_special_statuses() {
        let empty = send(&get(&[]), 200, &[], None);
        assert_eq!(empty.header("content-length"), Some("0"));
        assert_eq!(empty.header("etag"), None);
        assert_eq!(empty.header("content-type"), None);

        let no_content = send(&get(&[]), 204, &[], hello());
        assert_eq!(no_content.header("content-length"), None);
        assert!(no_content.header("etag").is_some());

        let reset = send(&get(&[]), 205, &[], hello());
        assert_eq!(reset.header("content-length"), Some("0"));
        assert_eq!(reset.header("content-type"), Some(TEXT_HTML));
        assert!(reset.body.is_empty());
    }

    #[test]
    fn preset_headers_replace_case_insensitively() {
        let preset = [
            ("x-powered-by".to_owned(), "me".to_owned()),
            ("X-Trace".to_owned(), "1".to_owned()),
        ];
        let out = send(&get(&[]), 400, &preset, hello());
        assert_eq!(out.header("X-Powered-By"), Some("me"));
        assert_eq!(out.header("x-trace"), Some("1"));
    }

    #[test]
    fn node_merges_repeated_request_headers() {
        let head = get(&[
            ("cookie", "a=1"),
            ("x-a", "1"),
            ("user-agent", "first"),
            ("cookie", "b=2"),
            ("x-a", "2"),
            ("user-agent", "second"),
            ("set-cookie", "s"),
        ]);
        let entries = head.header_entries();
        let names: Vec<&str> = entries.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, ["cookie", "x-a", "user-agent", "set-cookie"]);
        assert_eq!(head.header("cookie"), Some(JsString::from("a=1; b=2")));
        assert_eq!(head.header("x-a"), Some(JsString::from("1, 2")));
        assert_eq!(head.header("user-agent"), Some(JsString::from("first")));
    }
}
