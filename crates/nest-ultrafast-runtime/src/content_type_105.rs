//! content-type 1.0.5's `parse` and `format`, which express 5.2.1 (`@nestjs/platform-express`
//! before 12.2.0) formats a `res.send()` Content-Type with (M18 R10,
//! [`crate::releases::Releases::express_53`] `false`): `setCharset(type, 'utf-8')` of
//! express 5.2.1's `lib/utils.js` is [`set_charset`]. express 5.3.0 moved to content-type
//! 2.x, whose parser never fails and keeps the parameters in their order
//! (`response.rs`); 1.0.5 differs in two ways a handler can see:
//! - `format` writes the parameters sorted by name, so `charset` comes before `header`
//!   and after `a`: `text/csv; header=present` becomes `text/csv; charset=utf-8;
//!   header=present`;
//! - `parse` matches the header against RFC 7231 regular expressions and throws a
//!   `TypeError` (`invalid media type`, `invalid parameter format`) for anything else,
//!   for example `text/plain; a=b?c`, a parameter without a value, a trailing `;`, a tab
//!   around `=`; `format` throws `invalid parameter value` for a quoted value holding
//!   DEL. In express that throw leaves `res.send()`, so Nest's exception filter answers
//!   500 and logs the `TypeError`.
//!
//! Ported from content-type 1.0.5 `index.js` (https://github.com/jshttp/content-type,
//! npm `content-type@1.0.5`): the regular expressions `PARAM_REGEXP`, `TEXT_REGEXP`,
//! `TOKEN_REGEXP`, `QESC_REGEXP`, `QUOTE_REGEXP` and `TYPE_REGEXP` are written as
//! matchers of exactly those character classes, and `PARAM_REGEXP`'s global `exec` loop
//! as a match at the current index (a match further on throws the same error as none).
//! Checked against the package in Node on generated headers by `tests/content_type.rs`.
//!
//! content-type: The MIT License, Copyright (c) 2015 Douglas Christopher Wilson.
//! Permission is hereby granted, free of charge, to any person obtaining a copy of this
//! software and associated documentation files (the 'Software'), to deal in the Software
//! without restriction, including without limitation the rights to use, copy, modify,
//! merge, publish, distribute, sublicense, and/or sell copies of the Software, and to
//! permit persons to whom the Software is furnished to do so, subject to the following
//! conditions: The above copyright notice and this permission notice shall be included
//! in all copies or substantial portions of the Software. THE SOFTWARE IS PROVIDED 'AS
//! IS', WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO
//! THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND
//! NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY
//! CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR
//! OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR
//! OTHER DEALINGS IN THE SOFTWARE.

use crate::js::number::is_js_whitespace;

/// The message of the `TypeError` content-type 1.0.5 throws (V8 prints it as
/// `TypeError: <message>`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TypeError(pub &'static str);

/// `new ContentType(type)`: the type lower-cased and the parameters of a null-prototype
/// object, in the order they were first set (a later duplicate replaces the value).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ContentType {
    pub kind: String,
    pub parameters: Vec<(String, String)>,
}

impl ContentType {
    /// `obj.parameters[key] = value`
    pub fn set(&mut self, key: &str, value: &str) {
        match self.parameters.iter_mut().find(|(k, _)| k == key) {
            Some(slot) => slot.1 = value.to_owned(),
            None => self.parameters.push((key.to_owned(), value.to_owned())),
        }
    }
}

/// `tchar` of `TOKEN_REGEXP`/`TYPE_REGEXP`/`PARAM_REGEXP`: `[!#$%&'*+.^_`|~0-9A-Za-z-]`.
fn is_tchar(c: char) -> bool {
    c.is_ascii_alphanumeric() || "!#$%&'*+.^_`|~-".contains(c)
}

/// `TOKEN_REGEXP`: `/^[!#$%&'*+.^_`|~0-9A-Za-z-]+$/`
fn is_token(text: &str) -> bool {
    !text.is_empty() && text.chars().all(is_tchar)
}

/// `TYPE_REGEXP`: a token, `/`, a token.
fn is_type(text: &str) -> bool {
    text.split_once('/')
        .is_some_and(|(kind, subtype)| is_token(kind) && is_token(subtype))
}

/// `TEXT_REGEXP`: `/^[\u000b\u0020-\u007e\u0080-\u00ff]+$/` (no tab, no DEL).
fn is_text(text: &str) -> bool {
    !text.is_empty()
        && text
            .chars()
            .all(|c| matches!(c, '\u{0b}' | '\u{20}'..='\u{7e}' | '\u{80}'..='\u{ff}'))
}

/// `qdtext` of `PARAM_REGEXP`: `[\u000b\u0020\u0021\u0023-\u005b\u005d-\u007e\u0080-\u00ff]`.
fn is_qdtext(c: char) -> bool {
    matches!(c, '\u{0b}' | '\u{20}' | '\u{21}' | '\u{23}'..='\u{5b}' | '\u{5d}'..='\u{7e}' | '\u{80}'..='\u{ff}')
}

/// The character after `\` in a `quoted-pair` (and in `QESC_REGEXP`):
/// `[\u000b\u0020-\u00ff]`.
fn is_escapable(c: char) -> bool {
    matches!(c, '\u{0b}' | '\u{20}'..='\u{ff}')
}

/// `String.prototype.trim` on characters (none above U+FFFF is white space).
fn js_trim(text: &[char]) -> &[char] {
    let white = |c: &char| u16::try_from(u32::from(*c)).is_ok_and(is_js_whitespace);
    let start = text.iter().position(|c| !white(c)).unwrap_or(text.len());
    let end = text
        .iter()
        .rposition(|c| !white(c))
        .map_or(start, |i| i + 1);
    &text[start..end]
}

fn skip_spaces(text: &[char], mut at: usize) -> usize {
    while text.get(at) == Some(&' ') {
        at += 1;
    }
    at
}

fn skip_tokens(text: &[char], mut at: usize) -> usize {
    while text.get(at).is_some_and(|c| is_tchar(*c)) {
        at += 1;
    }
    at
}

/// `PARAM_REGEXP` matched at `at` (which holds `;`):
/// `; *(token) *= *("(?:qdtext|\\[\u000b\u0020-\u00ff])*"|token) *`. Returns the end
/// of the match, the key as written and the raw value (quotes included). Every step of
/// the pattern is forced by the next character, so the first way to match is the only one.
fn param_at(text: &[char], at: usize) -> Option<(usize, String, String)> {
    if text.get(at) != Some(&';') {
        return None;
    }
    let key_start = skip_spaces(text, at + 1);
    let key_end = skip_tokens(text, key_start);
    if key_end == key_start {
        return None;
    }
    let mut index = skip_spaces(text, key_end);
    if text.get(index) != Some(&'=') {
        return None;
    }
    let value_start = skip_spaces(text, index + 1);
    index = value_start;
    if text.get(index) == Some(&'"') {
        index += 1;
        loop {
            match text.get(index) {
                Some('"') => {
                    index += 1;
                    break;
                }
                Some('\\') if text.get(index + 1).is_some_and(|c| is_escapable(*c)) => index += 2,
                Some(c) if is_qdtext(*c) => index += 1,
                // The token alternative cannot start with `"` either.
                _ => return None,
            }
        }
    } else {
        index = skip_tokens(text, index);
        if index == value_start {
            return None;
        }
    }
    let value: String = text[value_start..index].iter().collect();
    let key: String = text[key_start..key_end].iter().collect();
    Some((skip_spaces(text, index), key, value))
}

/// `value.slice(1, -1)` of a quoted value, then `QESC_REGEXP` replaced by `$1`.
fn unquote(quoted: &str) -> String {
    let inner: Vec<char> = quoted.chars().collect();
    let inner = &inner[1..inner.len() - 1];
    let mut out = String::with_capacity(inner.len());
    let mut i = 0;
    while i < inner.len() {
        if inner[i] == '\\' && inner.get(i + 1).is_some_and(|c| is_escapable(*c)) {
            out.push(inner[i + 1]);
            i += 2;
        } else {
            out.push(inner[i]);
            i += 1;
        }
    }
    out
}

/// `parse(string)` of content-type 1.0.5 for a string header.
pub fn parse(header: &str) -> Result<ContentType, TypeError> {
    if header.is_empty() {
        return Err(TypeError("argument string is required"));
    }
    let text: Vec<char> = header.chars().collect();
    let semicolon = text.iter().position(|c| *c == ';');
    let kind: String = js_trim(&text[..semicolon.unwrap_or(text.len())])
        .iter()
        .collect();
    if !is_type(&kind) {
        return Err(TypeError("invalid media type"));
    }
    let mut parsed = ContentType {
        kind: kind.to_ascii_lowercase(),
        parameters: Vec::new(),
    };
    if let Some(mut index) = semicolon {
        // `PARAM_REGEXP.exec` from `lastIndex = index` while it matches; a match that
        // does not start at `index`, or none before the end, is `invalid parameter format`.
        while index < text.len() {
            let Some((end, key, value)) = param_at(&text, index) else {
                return Err(TypeError("invalid parameter format"));
            };
            index = end;
            let value = if value.starts_with('"') {
                unquote(&value)
            } else {
                value
            };
            parsed.set(&key.to_ascii_lowercase(), &value);
        }
    }
    Ok(parsed)
}

/// `qstring(val)`: a token as it is, other text quoted with `\` before `\` and `"`.
fn qstring(value: &str) -> Result<String, TypeError> {
    if is_token(value) {
        return Ok(value.to_owned());
    }
    if !value.is_empty() && !is_text(value) {
        return Err(TypeError("invalid parameter value"));
    }
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for c in value.chars() {
        if c == '\\' || c == '"' {
            out.push('\\');
        }
        out.push(c);
    }
    out.push('"');
    Ok(out)
}

/// `format(obj)` of content-type 1.0.5: the type, then the parameters sorted by name
/// (`Object.keys(parameters).sort()`, code-unit order).
pub fn format(content_type: &ContentType) -> Result<String, TypeError> {
    if !is_type(&content_type.kind) {
        return Err(TypeError("invalid type"));
    }
    let mut out = content_type.kind.clone();
    let mut names: Vec<&(String, String)> = content_type.parameters.iter().collect();
    names.sort_by(|a, b| a.0.encode_utf16().cmp(b.0.encode_utf16()));
    for (name, value) in names {
        if !is_token(name) {
            return Err(TypeError("invalid parameter name"));
        }
        out.push_str("; ");
        out.push_str(name);
        out.push('=');
        out.push_str(&qstring(value)?);
    }
    Ok(out)
}

/// `setCharset(type, charset)` of express 5.2.1's `lib/utils.js`: an empty type stays
/// as it is; otherwise parse, set `charset`, format.
pub fn set_charset(content_type: &str, charset: &str) -> Result<String, TypeError> {
    if content_type.is_empty() || charset.is_empty() {
        return Ok(content_type.to_owned());
    }
    let mut parsed = parse(content_type)?;
    parsed.set("charset", charset);
    format(&parsed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn charset_goes_where_the_names_sort_it() {
        assert_eq!(
            set_charset("text/csv; header=present", "utf-8").unwrap(),
            "text/csv; charset=utf-8; header=present"
        );
        assert_eq!(
            set_charset("Text/Plain; Charset=latin1; a=b", "utf-8").unwrap(),
            "text/plain; a=b; charset=utf-8"
        );
        assert_eq!(
            set_charset(" text/html ;  q = \"a \\\"b\\\\\" ", "utf-8").unwrap(),
            "text/html; charset=utf-8; q=\"a \\\"b\\\\\""
        );
        assert_eq!(set_charset("", "utf-8").unwrap(), "");
    }

    #[test]
    fn what_the_regular_expressions_refuse_throws() {
        for (header, message) in [
            ("nonsense", "invalid media type"),
            ("text/plain; a=b?c", "invalid parameter format"),
            ("text/plain;", "invalid parameter format"),
            ("text/plain; a", "invalid parameter format"),
            ("text/plain; a=b;", "invalid parameter format"),
            ("text/plain; a\t=b", "invalid parameter format"),
            ("text/plain; a=\"b", "invalid parameter format"),
            ("text/plain; a=\"\\\u{7f}\"", "invalid parameter value"),
        ] {
            assert_eq!(
                set_charset(header, "utf-8"),
                Err(TypeError(message)),
                "{header:?}"
            );
        }
        let mut bad = ContentType {
            kind: "text/plain".into(),
            parameters: Vec::new(),
        };
        bad.set("a b", "c");
        assert_eq!(format(&bad), Err(TypeError("invalid parameter name")));
        bad.kind = "text".into();
        assert_eq!(format(&bad), Err(TypeError("invalid type")));
    }
}
