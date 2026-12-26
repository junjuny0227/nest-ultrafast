//! Fastify's content type parsers as `FastifyAdapter` registers them: `application/json`
//! (secure-json-parse), `application/x-www-form-urlencoded` (fast-querystring) and
//! Fastify's own `text/plain`, each with the default `bodyLimit`.

use crate::{
    exception::Thrown,
    express::RequestHead,
    js::{JsString, Value, json, number},
};

use super::{Options, query};

/// Fastify's default `bodyLimit` (1 MiB).
pub const LIMIT: usize = 1_048_576;

/// A request whose body is refused, and whether Fastify closes the connection after the
/// reply (once a parser runs, as the client may still send).
#[derive(Debug)]
pub struct Refused {
    pub thrown: Thrown,
    pub close: bool,
}

/// `handleRequest()`'s body: `request.body`, `undefined` without one, of a body that is
/// there. `not_found`: no route matched, where a type without a parser is let through.
pub fn read(
    request: &RequestHead,
    raw: &[u8],
    not_found: bool,
    options: Options,
) -> Result<Value, Refused> {
    match check(request, not_found, options)? {
        None => Ok(Value::Undefined),
        Some(_) if raw.len() > LIMIT => Err(too_large()),
        Some(parser) => parse(parser, raw),
    }
}

/// `FST_ERR_CTP_BODY_TOO_LARGE`
pub fn too_large() -> Refused {
    Refused {
        thrown: Thrown::http_error(413, "Request body is too large"),
        close: true,
    }
}

/// The parser that reads the request's body (up to [`LIMIT`]), `None` when `request.body`
/// stays `undefined` and nothing reads it.
pub fn check(
    request: &RequestHead,
    not_found: bool,
    options: Options,
) -> Result<Option<Kind>, Refused> {
    let refuse = |status, message: &str| {
        Err(Refused {
            thrown: Thrown::http_error(status, message),
            close: false,
        })
    };
    // `bodywith`; Fastify never reads the body of any other method.
    let method = request.method.as_str();
    if !matches!(
        method,
        "DELETE" | "OPTIONS" | "PATCH" | "PUT" | "POST" | "QUERY"
    ) {
        return Ok(None);
    }
    let length = request.header("content-length");
    let parser = match request.header("content-type") {
        None if method == "QUERY" => {
            return refuse(400, "Method 'QUERY' must provide a 'Content-Type' header.");
        }
        None => {
            let empty = request.header("transfer-encoding").is_none()
                && length.as_ref().is_none_or(|length| length.eq_str("0"));
            if empty {
                return Ok(None);
            }
            None
        }
        Some(header) => match media_type(&header.to_string_lossy(), options) {
            None => return refuse(415, UNSUPPORTED),
            Some(media) => Kind::of(&media),
        },
    };
    let Some(parser) = parser else {
        return if not_found {
            Ok(None)
        } else {
            refuse(415, UNSUPPORTED)
        };
    };
    let declared = length.map_or(f64::NAN, |length| number::from_js_string(&length));
    if declared > LIMIT as f64 {
        return Err(too_large());
    }
    Ok(Some(parser))
}

/// `request.body`, from the bytes `parser` read.
pub fn parse(parser: Kind, raw: &[u8]) -> Result<Value, Refused> {
    parser.parse(raw).map_err(|thrown| Refused {
        thrown,
        close: true,
    })
}

const UNSUPPORTED: &str = "Unsupported Media Type";

/// A content type parser.
#[derive(Clone, Copy, Debug)]
pub enum Kind {
    Json,
    Form,
    Text,
}

impl Kind {
    fn of(media_type: &str) -> Option<Kind> {
        match media_type {
            "application/json" => Some(Kind::Json),
            "application/x-www-form-urlencoded" => Some(Kind::Form),
            "text/plain" => Some(Kind::Text),
            _ => None,
        }
    }

    fn parse(self, raw: &[u8]) -> Result<Value, Thrown> {
        // `buffer.toString()`: a byte order mark stays.
        let text = JsString::from(String::from_utf8_lossy(raw).as_ref());
        match self {
            Kind::Text => Ok(Value::String(text)),
            Kind::Form => {
                let form = query::parse(&text);
                if form.get(&JsString::from("__proto__")).is_some() {
                    return Err(Thrown::bad_request_message(Value::str(
                        "Object contains forbidden prototype property",
                    )));
                }
                Ok(Value::from_object(form))
            }
            Kind::Json if raw.is_empty() => Err(Thrown::http_error(
                400,
                "Body cannot be empty when content-type is set to 'application/json'",
            )),
            Kind::Json => secure_json(&text).ok_or_else(|| {
                Thrown::http_error(
                    400,
                    "Body is not valid JSON but content-type is set to 'application/json'",
                )
            }),
        }
    }
}

/// secure-json-parse with `protoAction` and `constructorAction` `'error'`; `None` where
/// it throws, for which Fastify has one message.
fn secure_json(text: &JsString) -> Option<Value> {
    let units = text.units();
    let value = match units.strip_prefix(&[0xFEFF]) {
        Some(rest) => json::parse(&JsString::from_units(rest.to_vec())),
        None => json::parse(text),
    }
    .ok()?;
    let (proto, constructor, prototype) = (
        JsString::from("__proto__"),
        JsString::from("constructor"),
        JsString::from("prototype"),
    );
    // Not recursive: a body nests as deep as the client likes.
    let mut next = vec![value.clone()];
    while let Some(node) = next.pop() {
        match &node {
            Value::Array(items) => next.extend(items.borrow().iter().cloned()),
            Value::Object(_) => {
                if node.has_own(&proto) {
                    return None;
                }
                if node.has_own(&constructor)
                    && let Ok(inner) = node.get(&constructor)
                    && matches!(inner, Value::Object(_))
                    && inner.has_own(&prototype)
                {
                    return None;
                }
                if let Value::Object(object) = &node {
                    next.extend(object.borrow().entries().map(|(_, value)| value.clone()));
                }
            }
            _ => {}
        }
    }
    Some(value)
}

/// The media type `getParser()` looks a parser up by, `None` for a `Content-Type` that is
/// not valid. Fastify parses the header, writes it back and parses that again.
fn media_type(header: &str, options: Options) -> Option<String> {
    let (media, params) = parse_content_type(header, options.strict_media_type)?;
    if params.is_empty() {
        return Some(media);
    }
    let written: Vec<String> = params
        .iter()
        .map(|(name, value)| format!("{name}=\"{value}\""))
        .collect();
    // A quote in a value is written bare: such a type matches no parser.
    match parse_content_type(
        &format!("{media}; {}", written.join("; ")),
        options.strict_media_type,
    ) {
        Some((media, _)) => Some(media),
        None => Some(String::new()),
    }
}

/// The white space `trim()` removes that a header can hold.
fn is_space(c: char) -> bool {
    matches!(c, '\t' | '\u{b}' | '\u{c}' | ' ' | '\u{a0}')
}

fn is_token(c: char) -> bool {
    c.is_ascii_alphanumeric() || "_!#$%&'*+.^`|~-".contains(c)
}

type Parameters = Vec<(String, String)>;

/// `new ContentType(header)`: the media type and, when they count (`strict`), its
/// parameters.
fn parse_content_type(header: &str, strict: bool) -> Option<(String, Parameters)> {
    let (media, list) = match header.split_once(';') {
        Some((media, list)) => (media, Some(list.trim_matches(is_space))),
        None => (header, None),
    };
    let (kind, subtype) = media.split_once('/')?;
    let kind = kind.trim_start_matches(is_space);
    let subtype = subtype.trim_end_matches(is_space);
    let valid = |text: &str| !text.is_empty() && text.chars().all(is_token);
    if !valid(kind) || !valid(subtype) {
        return None;
    }
    let params = match list {
        Some(list) if strict => parameters(list)?,
        _ => Vec::new(),
    };
    Some((format!("{kind}/{subtype}").to_ascii_lowercase(), params))
}

/// `*( OWS ";" OWS [ name "=" ( token / quoted-string ) ] )`, all of it; a repeated name
/// keeps its place and takes the last value.
fn parameters(list: &str) -> Option<Parameters> {
    let blank = |c: char| c == ' ' || c == '\t';
    let mut params: Parameters = Vec::new();
    let mut rest = list;
    while !rest.is_empty() {
        rest = rest.trim_start_matches(blank);
        let name_end = rest.find(|c| !is_token(c)).unwrap_or(rest.len());
        if name_end > 0 {
            let name = rest[..name_end].to_ascii_lowercase();
            rest = rest[name_end..].strip_prefix('=')?;
            let value;
            if let Some(quoted) = rest.strip_prefix('"') {
                let mut text = String::new();
                let mut chars = quoted.char_indices();
                let end = loop {
                    let (at, c) = chars.next()?;
                    match c {
                        '"' => break at,
                        '\\' => {
                            let (_, escaped) = chars.next()?;
                            if escaped != '\t' && escaped < ' ' {
                                return None;
                            }
                            text.push(escaped);
                        }
                        '\t' | ' '..='~' | '\u{80}'..='\u{ff}' => text.push(c),
                        _ => return None,
                    }
                };
                value = text;
                rest = &quoted[end + 1..];
            } else {
                let end = rest.find(|c| !is_token(c)).unwrap_or(rest.len());
                if end == 0 {
                    return None;
                }
                value = rest[..end].to_owned();
                rest = &rest[end..];
            }
            rest = rest.trim_start_matches(blank);
            match params.iter_mut().find(|(n, _)| *n == name) {
                Some(slot) => slot.1 = value,
                None => params.push((name, value)),
            }
        }
        rest = match rest.strip_prefix(';') {
            Some(rest) => rest,
            None if rest.is_empty() => rest,
            None => return None,
        };
    }
    Some(params)
}
