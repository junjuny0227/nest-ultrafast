//! Express 5 route matching (`router` 2 / `path-to-regexp` 8 with Express's defaults
//! `caseSensitive: false` and `strict: false`) for paths made of literal segments and
//! whole-segment `:name` parameters.

use crate::js::{JsString, uri};

/// A route path such as `/users/:id/posts`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pattern {
    segments: Vec<Segment>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Segment {
    Literal(String),
    /// `:name`, which path-to-regexp compiles to `([^\/]+)`.
    Param(String),
}

/// The outcome of matching one route against a request path.
#[derive(Debug, PartialEq, Eq)]
pub enum Match {
    No,
    /// `req.params`, in path order.
    Yes(Vec<(String, JsString)>),
    /// A parameter is not valid percent-encoding. The router passes
    /// `URIError("Failed to decode param '<raw>'")` with status 400 to the error handler.
    BadParam(String),
}

impl Pattern {
    /// Parses a normalized route path (`/` or `/a/:b`). Panics on anything else: the
    /// translator only emits paths it has checked.
    pub fn parse(path: &str) -> Pattern {
        assert!(
            path.starts_with('/'),
            "route path {path:?} must start with /"
        );
        let segments = path[1..]
            .split('/')
            .filter(|s| !s.is_empty())
            .map(|segment| match segment.strip_prefix(':') {
                Some(name) => Segment::Param(name.to_owned()),
                None => Segment::Literal(segment.to_owned()),
            })
            .collect();
        Pattern { segments }
    }

    /// Matches the raw request path (query string removed, nothing decoded).
    pub fn matches(&self, path: &str) -> Match {
        // `(?:\/$)?$`: one optional trailing slash.
        let path = match path.strip_suffix('/') {
            Some(rest) if !rest.is_empty() => rest,
            _ => path,
        };
        if self.segments.is_empty() {
            return if path == "/" {
                Match::Yes(Vec::new())
            } else {
                Match::No
            };
        }
        let Some(rest) = path.strip_prefix('/') else {
            return Match::No;
        };
        let parts: Vec<&str> = rest.split('/').collect();
        if parts.len() != self.segments.len() {
            return Match::No;
        }
        let mut raw_params = Vec::new();
        for (segment, part) in self.segments.iter().zip(&parts) {
            match segment {
                Segment::Literal(literal) if literal.eq_ignore_ascii_case(part) => {}
                Segment::Literal(_) => return Match::No,
                Segment::Param(_) if part.is_empty() => return Match::No,
                Segment::Param(name) => raw_params.push((name, *part)),
            }
        }
        let mut params = Vec::with_capacity(raw_params.len());
        for (name, raw) in raw_params {
            // `decodeParam` only decodes values that contain `%`.
            let raw_js = JsString::from(raw);
            let value = if raw.contains('%') {
                match uri::decode_uri_component(&raw_js) {
                    Some(value) => value,
                    None => return Match::BadParam(raw.to_owned()),
                }
            } else {
                raw_js
            };
            // A repeated name keeps the last value, in the first one's position.
            match params
                .iter_mut()
                .find(|(n, _): &&mut (String, JsString)| n == name)
            {
                Some(slot) => slot.1 = value,
                None => params.push((name.clone(), value)),
            }
        }
        Match::Yes(params)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn params(pattern: &str, path: &str) -> Option<Vec<(String, String)>> {
        match Pattern::parse(pattern).matches(path) {
            Match::Yes(params) => Some(
                params
                    .into_iter()
                    .map(|(k, v)| (k, v.to_string_lossy()))
                    .collect(),
            ),
            Match::No => None,
            Match::BadParam(raw) => Some(vec![("<bad>".into(), raw)]),
        }
    }

    fn literal(pattern: &str, path: &str) -> bool {
        params(pattern, path).is_some()
    }

    #[test]
    fn exact_and_root() {
        assert!(literal("/", "/"));
        assert!(literal("/cats", "/cats"));
        assert!(!literal("/cats", "/"));
        assert!(!literal("/", "/cats"));
    }

    #[test]
    fn case_insensitive() {
        assert!(literal("/cats/count", "/CATS/Count"));
    }

    #[test]
    fn one_optional_trailing_slash() {
        assert!(literal("/cats", "/cats/"));
        assert!(!literal("/cats", "/cats//"));
    }

    #[test]
    fn raw_path_is_not_decoded() {
        assert!(!literal("/cats", "/c%61ts"));
    }

    #[test]
    fn params_are_whole_segments_and_decoded() {
        assert_eq!(
            params("/users/:id", "/users/a%2Fb"),
            Some(vec![("id".into(), "a/b".into())])
        );
        assert_eq!(params("/users/:id", "/users/"), None);
        assert_eq!(params("/users/:id/x", "/users//x"), None);
        assert_eq!(
            params("/a/:x/b/:y", "/A/1/B/2/"),
            Some(vec![("x".into(), "1".into()), ("y".into(), "2".into())])
        );
        assert_eq!(
            params("/users/:id", "/users/%E0%A4%A"),
            Some(vec![("<bad>".into(), "%E0%A4%A".into())])
        );
        assert_eq!(
            params("/users/:id", "/users/a+b"),
            Some(vec![("id".into(), "a+b".into())])
        );
    }
}
