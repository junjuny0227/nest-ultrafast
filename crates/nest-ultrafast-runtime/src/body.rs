//! Nest's default body parsers: `express.json()` then
//! `express.urlencoded({ extended: true })` (body-parser 2), run for every request
//! before routing.

use crate::{
    exception::Thrown,
    js::{JsString, Object, Value, json, uri},
};

/// body-parser's default `limit` (100kb).
pub const LIMIT: usize = 102_400;

/// What the parsers leave in `req.body`, or the error they pass to `next(err)`.
pub enum Parsed {
    /// `req.body` (`undefined` when no parser handled the request).
    Body(Value),
    Failed(Thrown),
}

/// Runs the JSON and urlencoded parsers over a request. `content_length` is the
/// `Content-Length` header, `chunked` whether `Transfer-Encoding` was sent (either means
/// the request has a body, `type-is`'s `hasBody`).
pub fn parse(
    content_type: Option<&JsString>,
    content_encoding: Option<&JsString>,
    has_body: bool,
    content_length: Option<usize>,
    body: &[u8],
) -> Parsed {
    if !has_body {
        return Parsed::Body(Value::Undefined);
    }
    let Some(content_type) = content_type.map(|t| t.to_string_lossy()) else {
        return Parsed::Body(Value::Undefined);
    };
    let Some(media_type) = media_type(&content_type) else {
        return Parsed::Body(Value::Undefined);
    };
    let kind = match media_type.as_str() {
        "application/json" => Kind::Json,
        "application/x-www-form-urlencoded" => Kind::Urlencoded,
        _ => return Parsed::Body(Value::Undefined),
    };

    // `getCharset(req) || 'utf-8'`: an empty charset counts as none.
    let charset = charset(&content_type)
        .filter(|c| !c.is_empty())
        .unwrap_or_else(|| "utf-8".to_owned());
    let charset_ok = match kind {
        Kind::Json => charset.starts_with("utf-"),
        Kind::Urlencoded => charset == "utf-8" || charset == "iso-8859-1",
    };
    if !charset_ok {
        return Parsed::Failed(unsupported_charset(&charset));
    }

    let encoding = content_encoding
        .map(|e| e.to_string_lossy().to_lowercase())
        .filter(|e| !e.is_empty())
        .unwrap_or_else(|| "identity".to_owned());
    if encoding != "identity" {
        if ["deflate", "gzip", "br", "zstd"].contains(&encoding.as_str()) {
            return Parsed::Failed(Thrown::unsupported(format!(
                "a request body with `Content-Encoding: {encoding}`"
            )));
        }
        return Parsed::Failed(Thrown::http_error(
            415,
            &format!("unsupported content encoding \"{encoding}\""),
        ));
    }

    if content_length.is_some_and(|length| length > LIMIT) || body.len() > LIMIT {
        return Parsed::Failed(Thrown::http_error(413, "request entity too large"));
    }

    let text = match decode(body, &charset) {
        Ok(text) => text,
        Err(failure) => return Parsed::Failed(failure),
    };
    match kind {
        Kind::Json => parse_json(&text),
        Kind::Urlencoded => parse_urlencoded(&text, &charset),
    }
}

enum Kind {
    Json,
    Urlencoded,
}

/// `type-is`: the media type of a `Content-Type` header, lower-cased, if it is valid
/// (`content-type`'s lenient `parse` followed by `media-typer`'s `test`).
fn media_type(header: &str) -> Option<String> {
    let value = header.split(';').next().unwrap_or("");
    let value = value.trim_matches([' ', '\t']).to_lowercase();
    let trimmed = value.trim_matches(' ');
    let (kind, subtype) = trimmed.split_once('/')?;
    let valid = |part: &str, extra: &str| {
        let mut chars = part.chars();
        chars.next().is_some_and(|c| c.is_ascii_alphanumeric())
            && part.len() <= 127
            && chars
                .all(|c| c.is_ascii_alphanumeric() || "!#$&^_-".contains(c) || extra.contains(c))
    };
    (valid(kind, "") && valid(subtype, ".+")).then(|| trimmed.to_owned())
}

/// The `charset` parameter, lower-cased (`content-type`'s parameter parser).
fn charset(header: &str) -> Option<String> {
    let units: Vec<char> = header.chars().collect();
    let len = units.len();
    let is_ows = |c: char| c == ' ' || c == '\t';
    let skip_ows = |mut i: usize| {
        while i < len && is_ows(units[i]) {
            i += 1;
        }
        i
    };
    let skip_value = |mut i: usize| {
        while i < len && units[i] != ';' {
            i += 1;
        }
        i
    };
    let trailing_ows = |start: usize, mut end: usize| {
        while end > start && is_ows(units[end - 1]) {
            end -= 1;
        }
        end
    };
    let mut index = skip_value(skip_ows(0));
    let mut found: Option<String> = None;
    'parameter: while index < len {
        index = skip_ows(index + 1);
        let key_start = index;
        while index < len {
            let c = units[index];
            if c == ';' {
                continue 'parameter;
            }
            if c == '=' {
                let key_end = trailing_ows(key_start, index);
                let key: String = units[key_start..key_end]
                    .iter()
                    .collect::<String>()
                    .to_lowercase();
                index = skip_ows(index + 1);
                if index < len && units[index] == '"' {
                    index += 1;
                    let mut value = String::new();
                    while index < len {
                        let c = units[index];
                        index += 1;
                        if c == '"' {
                            index = skip_value(index);
                            if key == "charset" && found.is_none() {
                                found = Some(value.clone());
                            }
                            break;
                        }
                        if c == '\\' && index < len {
                            value.push(units[index]);
                            index += 1;
                            continue;
                        }
                        value.push(c);
                    }
                    continue 'parameter;
                }
                let value_start = index;
                index = skip_value(index);
                if key == "charset" && found.is_none() {
                    let value_end = trailing_ows(value_start, index);
                    found = Some(units[value_start..value_end].iter().collect());
                }
                continue 'parameter;
            }
            index += 1;
        }
    }
    found.map(|charset| charset.to_lowercase())
}

fn unsupported_charset(charset: &str) -> Thrown {
    Thrown::http_error(
        415,
        &format!("unsupported charset \"{}\"", charset.to_uppercase()),
    )
}

/// `iconv.decode(body, charset)` (which also drops a leading byte order mark).
fn decode(body: &[u8], charset: &str) -> Result<JsString, Thrown> {
    let text = if charset == "iso-8859-1" {
        JsString::from_latin1(body)
    } else {
        // iconv-lite's name lookup: lower case, no `:dddd` suffix, alphanumerics only.
        let canonical: String = charset
            .split_once(':')
            .filter(|(_, year)| year.len() == 4 && year.bytes().all(|b| b.is_ascii_digit()))
            .map_or(charset, |(name, _)| name)
            .chars()
            .filter(char::is_ascii_alphanumeric)
            .collect();
        match canonical.as_str() {
            "utf8" => JsString::from_utf8_lossy(body),
            "ucs2" | "utf16le" | "utf16be" | "utf16" | "utf32le" | "utf32be" | "utf32"
            | "ucs4le" | "ucs4be" | "ucs4" | "utf7" | "utf7imap" => {
                return Err(Thrown::unsupported(format!(
                    "a request body in charset {charset}"
                )));
            }
            _ => return Err(unsupported_charset(charset)),
        }
    };
    let units = text.units();
    Ok(match units.first() {
        Some(0xFEFF) => JsString::from_units(units[1..].to_vec()),
        _ => text,
    })
}

/// body-parser's strict JSON parser.
fn parse_json(text: &JsString) -> Parsed {
    let units = text.units();
    if units.is_empty() {
        return Parsed::Body(Value::from_object(Object::new()));
    }
    let first = units
        .iter()
        .copied()
        .find(|&u| !matches!(u, 0x20 | 0x09 | 0x0A | 0x0D));
    let parsed = match first {
        Some(c) if c == u16::from(b'{') || c == u16::from(b'[') => json::parse(text),
        _ => Err(strict_violation(text, first)),
    };
    match parsed {
        Ok(value) => Parsed::Body(value),
        Err(message) => Parsed::Failed(Thrown::bad_request_message(Value::String(message))),
    }
}

/// `createStrictSyntaxError`: body-parser parses a copy with everything from the first
/// character on replaced by `#`, then puts the original characters back into V8's message.
fn strict_violation(text: &JsString, first: Option<u16>) -> JsString {
    let units = text.units();
    let index = first.and_then(|c| units.iter().position(|&u| u == c));
    let partial: Vec<u16> = match index {
        Some(index) => units[..index]
            .iter()
            .copied()
            .chain(std::iter::repeat_n(u16::from(b'#'), units.len() - index))
            .collect(),
        None => Vec::new(),
    };
    let message =
        json::parse(&JsString::from_units(partial)).expect_err("a run of `#` is never valid JSON");
    let Some(index) = index else {
        return message;
    };
    let hash = u16::from(b'#');
    let message = message.units();
    let mut out = Vec::with_capacity(message.len());
    let mut i = 0;
    while i < message.len() {
        if message[i] == hash {
            let run = message[i..].iter().take_while(|&&u| u == hash).count();
            let end = (index + run).min(units.len());
            out.extend_from_slice(&units[index..end]);
            i += run;
        } else {
            out.push(message[i]);
            i += 1;
        }
    }
    JsString::from_units(out)
}

/// body-parser's extended urlencoded parser (`qs`) for flat keys.
fn parse_urlencoded(text: &JsString, charset: &str) -> Parsed {
    let units = text.units();
    if units.is_empty() {
        return Parsed::Body(Value::from_object(Object::new()));
    }
    let amp = u16::from(b'&');
    let count = units.iter().filter(|&&u| u == amp).count() + 1;
    if count > 1000 {
        return Parsed::Failed(Thrown::http_error(413, "too many parameters"));
    }

    // qs turns `%5B`/`%5D` into brackets before splitting keys from values.
    let clean = replace_bracket_escapes(units);
    let raw_parts: Vec<&[u16]> = units.split(|&u| u == amp).collect();
    let mut temp = Object::with_null_prototype();
    let mut combined: Vec<JsString> = Vec::new();
    for (index, part) in clean.split(|&u| u == amp).enumerate() {
        let equals = find(part, b"=");
        let bracket_equals = find(part, b"]=");
        let pos = match bracket_equals {
            None => equals,
            Some(be) if Some(be + 1) == equals => equals,
            Some(be) => {
                // `part.lastIndexOf('[', equalsPos)`; `]=` contains `=`, so `equals` is set.
                let opens_before = equals.is_some_and(|eq| part[..=eq].contains(&u16::from(b'[')));
                if !opens_before && find(raw_parts[index], b"]=").is_none() {
                    equals
                } else {
                    Some(be + 1)
                }
            }
        };
        let (raw_key, raw_value) = match pos {
            Some(pos) => (&part[..pos], Some(&part[pos + 1..])),
            None => (part, None),
        };
        let key = qs_decode(raw_key, charset);
        let value = raw_value.map_or_else(JsString::new, |v| qs_decode(v, charset));
        if key.units().contains(&u16::from(b'[')) {
            return Parsed::Failed(Thrown::unsupported(
                "a urlencoded body with bracket keys (`a[b]=c`)".to_owned(),
            ));
        }
        let value = Value::String(value);
        match temp.get_mut(&key) {
            None => temp.set(key, value),
            Some(existing) => {
                if let (Value::Array(items), true) = (&mut *existing, combined.contains(&key)) {
                    items.borrow().push(value);
                } else {
                    let first = std::mem::replace(existing, Value::Undefined);
                    *existing = Value::array(vec![first, value]);
                    combined.push(key);
                }
            }
        }
    }

    let mut body = Object::new();
    for (key, value) in temp.entries() {
        // qs drops an empty key and `__proto__` (it never assigns that one).
        if key.is_empty() || key.eq_str("__proto__") {
            continue;
        }
        body.set(key.clone(), value.clone());
    }
    Parsed::Body(Value::from_object(body))
}

fn replace_bracket_escapes(units: &[u16]) -> Vec<u16> {
    let mut out = Vec::with_capacity(units.len());
    let mut i = 0;
    while i < units.len() {
        if units[i] == u16::from(b'%') && i + 2 < units.len() {
            let a = units[i + 1];
            let b = units[i + 2] | 0x20;
            if a == u16::from(b'5') && (b == u16::from(b'b') || b == u16::from(b'd')) {
                out.push(if b == u16::from(b'b') {
                    u16::from(b'[')
                } else {
                    u16::from(b']')
                });
                i += 3;
                continue;
            }
        }
        out.push(units[i]);
        i += 1;
    }
    out
}

fn find(haystack: &[u16], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|w| w.iter().zip(needle).all(|(&a, &b)| a == u16::from(b)))
}

/// `qs`'s default decoder.
fn qs_decode(s: &[u16], charset: &str) -> JsString {
    let plus = u16::from(b'+');
    let without_plus: Vec<u16> = s
        .iter()
        .map(|&u| if u == plus { u16::from(b' ') } else { u })
        .collect();
    let without_plus = JsString::from_units(without_plus);
    if !s.contains(&u16::from(b'%')) {
        return without_plus;
    }
    if charset == "iso-8859-1" {
        // `str.replace(/%[0-9a-f]{2}/gi, unescape)`
        let units = without_plus.units();
        let mut out = Vec::with_capacity(units.len());
        let mut i = 0;
        while i < units.len() {
            if units[i] == u16::from(b'%')
                && let (Some(hi), Some(lo)) = (
                    units.get(i + 1).and_then(|&u| uri::hex_digit(u)),
                    units.get(i + 2).and_then(|&u| uri::hex_digit(u)),
                )
            {
                out.push(u16::from(hi * 16 + lo));
                i += 3;
                continue;
            }
            out.push(units[i]);
            i += 1;
        }
        return JsString::from_units(out);
    }
    uri::decode_uri_component(&without_plus).unwrap_or(without_plus)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body(content_type: &str, text: &str) -> Result<String, String> {
        match parse(
            Some(&JsString::from(content_type)),
            None,
            true,
            Some(text.len()),
            text.as_bytes(),
        ) {
            Parsed::Body(value) => Ok(json::stringify(&value)
                .unwrap()
                .map_or_else(|| "undefined".to_owned(), |s| s.to_string_lossy())),
            Parsed::Failed(thrown) => Err(thrown.describe()),
        }
    }

    #[test]
    fn json_bodies() {
        assert_eq!(body("application/json", "").as_deref(), Ok("{}"));
        assert_eq!(
            body("Application/JSON; charset=UTF-8", " [1] ").as_deref(),
            Ok("[1]")
        );
        assert_eq!(body("text/plain", "{}").as_deref(), Ok("undefined"));
        assert_eq!(body("application/json", "\u{feff}{}").as_deref(), Ok("{}"));
    }

    #[test]
    fn strict_mode_rewrites_the_v8_message() {
        assert_eq!(
            body("application/json", "\"just a string\""),
            Err(r#"400 {"message":"Unexpected token '\"', \"\"just a string\"\" is not valid JSON","error":"Bad Request","statusCode":400}"#.to_owned())
        );
        assert_eq!(
            body("application/json", "   "),
            Err(r#"400 {"message":"Unexpected end of JSON input","error":"Bad Request","statusCode":400}"#.to_owned())
        );
    }

    #[test]
    fn charsets() {
        assert_eq!(
            body("application/json; charset=latin1", "{}"),
            Err(r#"415 {"statusCode":415,"message":"unsupported charset \"LATIN1\""}"#.to_owned())
        );
        assert_eq!(
            body("application/json; charset=\"utf-9\"", "{}"),
            Err(r#"415 {"statusCode":415,"message":"unsupported charset \"UTF-9\""}"#.to_owned())
        );
    }

    #[test]
    fn urlencoded_flat_keys() {
        assert_eq!(
            body(
                "application/x-www-form-urlencoded",
                "name=Tom+Cat&tag=a&tag=b&enc=%C3%A9&bad=%E0%A4&=x&__proto__=y&2=z"
            )
            .as_deref(),
            Ok(r#"{"2":"z","name":"Tom Cat","tag":["a","b"],"enc":"é","bad":"%E0%A4"}"#)
        );
        assert!(body("application/x-www-form-urlencoded", "a[b]=c").is_err());
    }

    #[test]
    fn media_types() {
        assert_eq!(
            media_type("application/json; x=y").as_deref(),
            Some("application/json")
        );
        assert_eq!(media_type(" text/html ").as_deref(), Some("text/html"));
        assert_eq!(media_type("json"), None);
        assert_eq!(
            charset("text/plain; Charset=\"UTF-8\"; charset=x").as_deref(),
            Some("utf-8")
        );
    }
}
