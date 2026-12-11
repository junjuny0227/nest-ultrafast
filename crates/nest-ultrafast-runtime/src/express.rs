//! Express 5 `res.send` semantics: the exact headers, weak ETag, request freshness
//! (`304 Not Modified`) and `HEAD` handling that a Nest app on Express produces.

use base64::{Engine, engine::general_purpose::STANDARD};
use sha1::{Digest, Sha1};

pub const TEXT_HTML: &str = "text/html; charset=utf-8";
pub const APPLICATION_JSON: &str = "application/json; charset=utf-8";

/// The parts of an incoming request that `res.send` looks at.
#[derive(Debug, Default)]
pub struct RequestHead {
    pub method: String,
    /// `req.originalUrl`: the raw request target, path and query string.
    pub original_url: String,
    /// Lower-case header names; repeated headers joined with `", "` as Node does.
    pub headers: Vec<(String, String)>,
}

impl RequestHead {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    /// `req.path`
    pub fn path(&self) -> &str {
        self.original_url
            .split_once('?')
            .map_or(self.original_url.as_str(), |(path, _)| path)
    }
}

/// A body plus the `Content-Type` that `res.send`/`res.json` sets for it.
#[derive(Debug)]
pub struct Payload {
    pub content_type: &'static str,
    pub body: Vec<u8>,
}

/// The response, ready to write.
#[derive(Debug, PartialEq, Eq)]
pub struct Outgoing {
    pub status: u16,
    pub headers: Vec<(&'static str, String)>,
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

/// `res.status(status).send(payload)` in Express 5.
pub fn send(request: &RequestHead, status: u16, payload: Payload) -> Outgoing {
    let etag = weak_etag(&payload.body);
    let mut headers = vec![
        ("X-Powered-By", "Express".to_owned()),
        ("Content-Type", payload.content_type.to_owned()),
        ("Content-Length", payload.body.len().to_string()),
        ("ETag", etag.clone()),
    ];
    let mut status = status;
    let mut body = payload.body;

    if is_fresh(request, status, &etag) {
        status = 304;
    }
    if status == 204 || status == 304 {
        headers.retain(|(name, _)| !matches!(*name, "Content-Type" | "Content-Length"));
        body.clear();
    }
    if request.method == "HEAD" {
        body.clear();
    }
    Outgoing {
        status,
        headers,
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
fn is_fresh(request: &RequestHead, status: u16, etag: &str) -> bool {
    if request.method != "GET" && request.method != "HEAD" {
        return false;
    }
    if !((200..300).contains(&status) || status == 304) {
        return false;
    }
    let modified_since = request
        .header("if-modified-since")
        .filter(|v| !v.is_empty());
    let none_match = request.header("if-none-match").filter(|v| !v.is_empty());
    if modified_since.is_none() && none_match.is_none() {
        return false;
    }
    if request.header("cache-control").is_some_and(has_no_cache) {
        return false;
    }
    if let Some(none_match) = none_match {
        if none_match == "*" {
            return true;
        }
        let matched = token_list(none_match)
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
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
        }
    }

    fn hello() -> Payload {
        Payload {
            content_type: TEXT_HTML,
            body: b"Hello World!".to_vec(),
        }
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
        let out = send(&get(&[]), 200, hello());
        assert_eq!(out.status, 200);
        assert_eq!(out.header("x-powered-by"), Some("Express"));
        assert_eq!(out.header("content-type"), Some(TEXT_HTML));
        assert_eq!(out.header("content-length"), Some("12"));
        assert_eq!(out.body, b"Hello World!");
    }

    #[test]
    fn matching_if_none_match_is_304_without_entity_headers() {
        let etag = weak_etag(b"Hello World!");
        let out = send(&get(&[("if-none-match", &etag)]), 200, hello());
        assert_eq!(out.status, 304);
        assert_eq!(out.header("content-type"), None);
        assert_eq!(out.header("content-length"), None);
        assert_eq!(out.header("etag"), Some(etag.as_str()));
        assert!(out.body.is_empty());
    }

    #[test]
    fn freshness_rules() {
        let etag = weak_etag(b"Hello World!");
        let status = |headers: &[(&str, &str)]| send(&get(headers), 200, hello()).status;
        assert_eq!(status(&[("if-none-match", "*")]), 304);
        assert_eq!(status(&[("if-none-match", "\"other\"")]), 200);
        assert_eq!(status(&[("if-none-match", &format!("\"a\", {etag}"))]), 304);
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
        assert_eq!(send(&post, 201, hello()).status, 201);
        assert_eq!(
            send(&get(&[("if-none-match", &etag)]), 404, hello()).status,
            404
        );
    }

    #[test]
    fn head_keeps_headers_and_drops_body() {
        let mut head = get(&[]);
        head.method = "HEAD".into();
        let out = send(&head, 200, hello());
        assert_eq!(out.header("content-length"), Some("12"));
        assert!(out.body.is_empty());
    }
}
