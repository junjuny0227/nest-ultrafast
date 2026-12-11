//! Express 5 route matching (`router` 2 / `path-to-regexp` 8 with Express's defaults
//! `caseSensitive: false` and `strict: false`), limited to literal paths.

/// Whether a literal route path matches the request path (query string already removed).
///
/// - Case-insensitive: `/CATS` matches `/cats`.
/// - One trailing slash is optional: `/cats/` matches `/cats`.
/// - The comparison is on the raw path: `/c%61ts` does not match `/cats`.
pub fn matches_literal(route_path: &str, request_path: &str) -> bool {
    strip_one_trailing_slash(route_path)
        .eq_ignore_ascii_case(strip_one_trailing_slash(request_path))
}

fn strip_one_trailing_slash(path: &str) -> &str {
    match path.strip_suffix('/') {
        Some(rest) if !rest.is_empty() => rest,
        _ => path,
    }
}

#[cfg(test)]
mod tests {
    use super::matches_literal;

    #[test]
    fn exact_and_root() {
        assert!(matches_literal("/", "/"));
        assert!(matches_literal("/cats", "/cats"));
        assert!(!matches_literal("/cats", "/"));
        assert!(!matches_literal("/", "/cats"));
    }

    #[test]
    fn case_insensitive() {
        assert!(matches_literal("/cats/count", "/CATS/Count"));
    }

    #[test]
    fn one_optional_trailing_slash() {
        assert!(matches_literal("/cats", "/cats/"));
        assert!(!matches_literal("/cats", "/cats//"));
    }

    #[test]
    fn raw_path_is_not_decoded() {
        assert!(!matches_literal("/cats", "/c%61ts"));
    }
}
