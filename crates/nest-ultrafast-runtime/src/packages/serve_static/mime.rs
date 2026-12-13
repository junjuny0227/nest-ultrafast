//! `mime.contentType(extname(path))` of the `mime-types` package, as `send` sets
//! `Content-Type`: the type of the extension (case-insensitive) with its charset, or
//! `application/octet-stream`.

use super::mime_table::CONTENT_TYPES;

/// The `Content-Type` `send` sets for a file whose `extname` is `ext` (`.html`, or
/// `""` for none).
pub fn content_type(ext: &str) -> &'static str {
    let key = ext.strip_prefix('.').unwrap_or(ext).to_lowercase();
    CONTENT_TYPES
        .binary_search_by(|(e, _)| (*e).cmp(key.as_str()))
        .map_or("application/octet-stream", |i| CONTENT_TYPES[i].1)
}

#[cfg(test)]
mod tests {
    use super::content_type;

    #[test]
    fn known_and_unknown_extensions() {
        assert_eq!(content_type(".html"), "text/html; charset=utf-8");
        assert_eq!(content_type(".HTML"), "text/html; charset=utf-8");
        assert_eq!(content_type(".svg"), "image/svg+xml");
        assert_eq!(content_type(".json"), "application/json; charset=utf-8");
        assert_eq!(content_type(""), "application/octet-stream");
        assert_eq!(content_type("."), "application/octet-stream");
        assert_eq!(content_type(".nope"), "application/octet-stream");
    }

    #[test]
    fn table_is_sorted() {
        assert!(super::CONTENT_TYPES.windows(2).all(|w| w[0].0 < w[1].0));
    }
}
