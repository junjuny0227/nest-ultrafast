//! The `Content-Type` @fastify/send gives a file: `mime` 3's type of its name, with
//! `; charset=utf-8` for the types its `isUtf8MimeType()` names. The table is what Express's
//! `send` answers ([`serve_static::content_type`]) with the extensions that differ
//! ([`super::mime_table`]).

use super::mime_table::DIFFERENCES;
use crate::packages::serve_static;

/// `mime.getType(path)`, or `application/octet-stream`. A name that is only an extension
/// (`.json`) has none.
pub fn content_type(path: &str) -> &'static str {
    // `mime`'s patterns read the first line of the name only (`.` stops at a line break).
    let last = after_last(path, &['/', '\\']).to_lowercase();
    let extension = after_last(&last, &['.']);
    if extension.encode_utf16().count() + 1 >= last.encode_utf16().count() {
        return "application/octet-stream";
    }
    match DIFFERENCES.binary_search_by(|(name, _)| (*name).cmp(extension)) {
        Ok(at) => DIFFERENCES[at].1,
        Err(_) => serve_static::content_type(extension),
    }
}

/// What follows the last of `marks` in the first line of `text`.
fn after_last<'a>(text: &'a str, marks: &[char]) -> &'a str {
    let line = text
        .find(['\n', '\r', '\u{2028}', '\u{2029}'])
        .unwrap_or(text.len());
    text[..line].rfind(marks).map_or(text, |at| &text[at + 1..])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_with_and_without_a_type() {
        for (path, expected) in [
            ("/a/b.js", "application/javascript; charset=utf-8"),
            ("/a/B.HTML", "text/html; charset=utf-8"),
            ("/a/...txt", "text/plain; charset=utf-8"),
            ("/a/.json", "application/octet-stream"),
            ("/a/json", "application/octet-stream"),
            ("/a/x.", "application/octet-stream"),
            ("/a.txt/x", "application/octet-stream"),
        ] {
            assert_eq!(content_type(path), expected, "{path}");
        }
    }

    #[test]
    fn table_is_sorted() {
        assert!(DIFFERENCES.windows(2).all(|w| w[0].0 < w[1].0));
    }
}
