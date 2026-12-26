//! The body parsers of body-parser 2.4 (`express.json()`, `express.urlencoded()`,
//! `express.text()`, `express.raw()`): Nest's defaults (`express.json()` then
//! `express.urlencoded({ extended: true })`, mounted by `init()` unless `bodyParser:
//! false`), and the ones the application mounts with `app.useBodyParser(type, options)`
//! or `app.use([path, ]json(options))`, with their options. With Nest's `rawBody: true`,
//! the parsers Nest creates keep the bytes they read as `req.rawBody`.

use crate::{
    exception::Thrown,
    express::RequestHead,
    js::{self, JsString, Object, Value, json, number, uri},
};

/// body-parser's default `limit` (100kb).
pub const LIMIT: usize = 102_400;

/// Which parser.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Json,
    Urlencoded,
    Text,
    Raw,
}

impl Kind {
    /// The name of the function body-parser returns: Nest's `isMiddlewareApplied()`
    /// looks for `jsonParser` and `urlencodedParser` before it mounts its own.
    pub fn function_name(self) -> &'static str {
        match self {
            Kind::Json => "jsonParser",
            Kind::Urlencoded => "urlencodedParser",
            Kind::Text => "textParser",
            Kind::Raw => "rawParser",
        }
    }

    fn default_type(self) -> &'static str {
        match self {
            Kind::Json => "application/json",
            Kind::Urlencoded => "application/x-www-form-urlencoded",
            Kind::Text => "text/plain",
            Kind::Raw => "application/octet-stream",
        }
    }
}

/// One parser with its normalized options.
#[derive(Clone, Debug)]
pub struct Parser {
    pub kind: Kind,
    /// `bytes.parse(limit)`: compared with the body's length as a number.
    limit: f64,
    inflate: bool,
    /// `strict` of the JSON parser.
    strict: bool,
    /// `parameterLimit` of the urlencoded parser.
    parameter_limit: f64,
    /// `extended` of the urlencoded parser (qs with depth 32, or 0).
    extended: bool,
    /// `defaultCharset` (`utf-8` or `iso-8859-1`).
    default_charset: String,
    /// Nest's `verify` for `rawBody: true`: `req.rawBody` is the bytes read.
    raw_body: bool,
}

/// What a parser did with a request.
pub enum Outcome {
    /// Not its request (no body, another type): `next()`.
    Skipped,
    /// `req.body`, and the bytes for `req.rawBody`.
    Parsed { body: Value, raw: Option<Vec<u8>> },
    /// `next(err)`.
    Failed(Thrown),
}

/// What a parser makes of a request's head.
pub enum Check {
    /// Not its request (no body, another type): `next()`.
    Skip,
    /// `next(err)` before anything is read.
    Fail(Thrown),
    /// `next(err)` once the body is read off (`dump(req)` of body-parser's `read()`).
    FailAfter(Thrown),
    /// The body, up to the limit; over it, [`too_large`] once the rest is read off.
    Read { limit: f64 },
}

impl Parser {
    /// The parser with body-parser's defaults (Nest's: `extended: true` for urlencoded).
    pub fn new(kind: Kind, raw_body: bool) -> Parser {
        Parser {
            kind,
            limit: LIMIT as f64,
            inflate: true,
            strict: true,
            parameter_limit: 1000.0,
            extended: true,
            default_charset: "utf-8".to_owned(),
            raw_body,
        }
    }

    /// `express[kind](options)` as body-parser 2.4 normalizes `options` (with Nest's
    /// `verify` when `raw_body`). A value body-parser throws for, or an option that runs
    /// code (`verify`, `reviver`, a `type` function), is refused.
    pub fn with_options(kind: Kind, options: &Value, raw_body: bool) -> Result<Parser, Thrown> {
        let mut parser = Parser::new(kind, raw_body);
        let refuse = |what: String| Err(Thrown::unsupported(what));
        let name = kind.function_name();
        let get = |key: &str| -> Result<Value, Thrown> {
            match options {
                Value::Undefined | Value::Null => Ok(Value::Undefined),
                other => Ok(js::get(other, key)?),
            }
        };
        let limit = get("limit")?;
        if !matches!(limit, Value::Undefined | Value::Null) {
            match bytes_parse(&limit) {
                Some(limit) => parser.limit = limit,
                None => {
                    return refuse(format!(
                        "a body parser `limit` that body-parser refuses (`TypeError: option limit \"{}\" is invalid`, which fails Nest's start too)",
                        limit.to_js_string()?.to_string_lossy()
                    ));
                }
            }
        }
        parser.inflate = !matches!(get("inflate")?, Value::Bool(false));
        let kind_type = get("type")?;
        match &kind_type {
            v if !v.truthy() => {}
            Value::String(t) if t.eq_str(kind.default_type()) => {}
            _ => {
                return refuse(format!(
                    "the `type` option of `{name}` (only its default type is reproduced)"
                ));
            }
        }
        if get("verify")?.truthy() {
            return refuse(format!("a `verify` function of `{name}`"));
        }
        match kind {
            Kind::Json => {
                if !matches!(get("reviver")?, Value::Undefined) {
                    return refuse("a `reviver` of `jsonParser`".to_owned());
                }
                parser.strict = !matches!(get("strict")?, Value::Bool(false));
            }
            Kind::Urlencoded => {
                // `extended` only changes how keys with brackets read (`parse_urlencoded`).
                parser.extended = get("extended")?.truthy();
                let limit = get("parameterLimit")?;
                if !matches!(limit, Value::Undefined) {
                    let n = limit.to_number()?;
                    if n.is_nan() || n < 1.0 {
                        return refuse("a `parameterLimit` body-parser refuses (`TypeError: option parameterLimit must be a positive number`)".to_owned());
                    }
                    parser.parameter_limit = if n.is_finite() {
                        f64::from(to_int32(n))
                    } else {
                        n
                    };
                }
                for key in ["charsetSentinel", "interpretNumericEntities"] {
                    if get(key)?.truthy() {
                        return refuse(format!("the `{key}` option of `urlencodedParser`"));
                    }
                }
                let depth = get("depth")?;
                if !matches!(depth, Value::Undefined) {
                    let n = depth.to_number()?;
                    if n.is_nan() || n < 0.0 {
                        return refuse("a `depth` body-parser refuses (`TypeError: option depth must be a zero or a positive number`)".to_owned());
                    }
                }
            }
            Kind::Text | Kind::Raw => {}
        }
        if matches!(kind, Kind::Text | Kind::Urlencoded) {
            let charset = get("defaultCharset")?;
            if charset.truthy() {
                let text = charset.to_js_string()?.to_string_lossy();
                if kind == Kind::Urlencoded && text != "utf-8" && text != "iso-8859-1" {
                    return refuse("a `defaultCharset` body-parser refuses (`TypeError: option defaultCharset must be either utf-8 or iso-8859-1`)".to_owned());
                }
                parser.default_charset = text;
            }
        }
        Ok(parser)
    }

    /// body-parser's `read()` for this parser over a body that is there.
    pub fn run(&self, request: &RequestHead, body: &[u8]) -> Outcome {
        match self.check(request) {
            Check::Skip => Outcome::Skipped,
            Check::Fail(thrown) | Check::FailAfter(thrown) => Outcome::Failed(thrown),
            Check::Read { limit } if body.len() as f64 > limit => Outcome::Failed(too_large()),
            Check::Read { .. } => self.parse(request, body),
        }
    }

    /// What body-parser's `read()` decides before it reads: whether the request is its,
    /// then the charset, the encoding and the declared length.
    pub fn check(&self, request: &RequestHead) -> Check {
        let content_length = request.header("content-length");
        let has_body = request.header("transfer-encoding").is_some()
            || content_length
                .as_ref()
                .is_some_and(|length| !number::from_js_string(length).is_nan());
        if !has_body {
            return Check::Skip;
        }
        let Some(content_type) = request.header("content-type").map(|t| t.to_string_lossy()) else {
            return Check::Skip;
        };
        if media_type(&content_type).as_deref() != Some(self.kind.default_type()) {
            return Check::Skip;
        }
        let charset = self.charset(&content_type);
        if let Some(charset) = &charset {
            let valid = match self.kind {
                Kind::Json => charset.starts_with("utf-"),
                Kind::Urlencoded => charset == "utf-8" || charset == "iso-8859-1",
                Kind::Text | Kind::Raw => true,
            };
            if !valid {
                return Check::Fail(unsupported_charset(charset));
            }
            // With `verify`, an unknown charset fails before anything is read.
            if self.raw_body
                && let Err(failure) = known_charset(charset)
            {
                return Check::Fail(failure);
            }
        }
        let encoding = request
            .header("content-encoding")
            .map(|e| e.to_string_lossy().to_lowercase())
            .filter(|e| !e.is_empty())
            .unwrap_or_else(|| "identity".to_owned());
        if encoding != "identity" {
            if !self.inflate {
                return Check::Fail(Thrown::http_error(415, "content encoding unsupported"));
            }
            if ["deflate", "gzip", "br", "zstd"].contains(&encoding.as_str()) {
                return Check::Fail(Thrown::unsupported(format!(
                    "a request body with `Content-Encoding: {encoding}`"
                )));
            }
            return Check::Fail(Thrown::http_error(
                415,
                &format!("unsupported content encoding \"{encoding}\""),
            ));
        }
        // raw-body: a declared length over the limit fails before reading.
        let declared = content_length.map(|length| number::from_js_string(&length));
        if declared.is_some_and(|length| length > self.limit) {
            return Check::FailAfter(too_large());
        }
        if !self.raw_body
            && let Some(charset) = &charset
            && let Err(failure) = known_charset(charset)
        {
            return Check::FailAfter(failure);
        }
        Check::Read { limit: self.limit }
    }

    /// `getCharset(req) || defaultCharset`; the raw parser skips the charset.
    fn charset(&self, content_type: &str) -> Option<String> {
        (self.kind != Kind::Raw).then(|| {
            charset(content_type)
                .filter(|c| !c.is_empty())
                .unwrap_or_else(|| self.default_charset.clone())
        })
    }

    /// What follows the reading, for a request [`Parser::check`] wanted the body of:
    /// `verify`, then the parse.
    pub fn parse(&self, request: &RequestHead, body: &[u8]) -> Outcome {
        let content_type = request.header("content-type").map(|t| t.to_string_lossy());
        let charset = self.charset(content_type.as_deref().unwrap_or_default());
        let raw = self.raw_body.then(|| body.to_vec());
        let Some(charset) = charset else {
            return Outcome::Parsed {
                body: js::node::buffer(body.to_vec()),
                raw,
            };
        };
        let text = match decode(body, &charset) {
            Ok(text) => text,
            Err(failure) => return Outcome::Failed(failure),
        };
        let parsed = match self.kind {
            Kind::Json if text.units().is_empty() => Ok(Value::from_object(Object::new())),
            Kind::Json if self.strict => parse_json(&text),
            Kind::Json => json::parse(&text)
                .map_err(|message| Thrown::bad_request_message(Value::String(message))),
            Kind::Urlencoded => {
                parse_urlencoded(&text, &charset, self.parameter_limit, self.extended)
            }
            Kind::Text | Kind::Raw => Ok(Value::String(text)),
        };
        match parsed {
            Ok(body) => Outcome::Parsed { body, raw },
            Err(failure) => Outcome::Failed(failure),
        }
    }
}

/// ECMAScript's ToInt32 (`n | 0`) of a finite number.
fn to_int32(n: f64) -> i32 {
    let truncated = n.trunc().rem_euclid(4_294_967_296.0);
    if truncated >= 2_147_483_648.0 {
        (truncated - 4_294_967_296.0) as i32
    } else {
        truncated as i32
    }
}

/// raw-body's error for a body over the limit.
pub fn too_large() -> Thrown {
    Thrown::http_error(413, "request entity too large")
}

/// bytes 3.1.2's `parse(value)`: a number as it is, a string with a unit (`kb` to
/// `pb`, 1024-based, floored) or a leading integer; `None` for anything else.
fn bytes_parse(value: &Value) -> Option<f64> {
    match value {
        Value::Number(n) if !n.is_nan() => Some(*n),
        Value::String(text) => {
            let text = text.to_string_lossy();
            let lower = text.to_ascii_lowercase();
            let unit = [("kb", 10), ("mb", 20), ("gb", 30), ("tb", 40), ("pb", 50)]
                .into_iter()
                .find(|(unit, _)| lower.ends_with(unit));
            // `/^((-|\+)?(\d+(?:\.\d+)?)) *(kb|mb|gb|tb|pb)$/i`
            if let Some((unit, shift)) = unit {
                let number = lower[..lower.len() - unit.len()].trim_end_matches(' ');
                let digits = number.strip_prefix(['-', '+']).unwrap_or(number);
                let (whole, fraction) = digits.split_once('.').unwrap_or((digits, "1"));
                let valid = !whole.is_empty()
                    && whole.bytes().all(|b| b.is_ascii_digit())
                    && !fraction.is_empty()
                    && fraction.bytes().all(|b| b.is_ascii_digit());
                if valid {
                    let value = number::from_js_string(&JsString::from(number));
                    return Some((2f64.powi(shift) * value).floor());
                }
            }
            match js::parse_int(&Value::str(&text), true) {
                Ok(Value::Number(n)) if !n.is_nan() => Some(n),
                _ => None,
            }
        }
        _ => None,
    }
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

/// iconv-lite's name lookup: lower case, no `:dddd` suffix, alphanumerics only.
fn canonical_charset(charset: &str) -> String {
    charset
        .split_once(':')
        .filter(|(_, year)| year.len() == 4 && year.bytes().all(|b| b.is_ascii_digit()))
        .map_or(charset, |(name, _)| name)
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect()
}

/// `iconv.encodingExists(charset)` for the charsets the parsers decode (UTF-8 and
/// ISO-8859-1); the ones of the UTF family iconv-lite knows are refused, and so is any
/// other name that is not a UTF one (iconv-lite knows hundreds, which are not
/// reproduced), since only a name iconv-lite does not know is Node's 415.
fn known_charset(charset: &str) -> Result<(), Thrown> {
    if charset == "iso-8859-1" {
        return Ok(());
    }
    match canonical_charset(charset).as_str() {
        "utf8" => Ok(()),
        "ucs2" | "utf16le" | "utf16be" | "utf16" | "utf32le" | "utf32be" | "utf32" | "ucs4le"
        | "ucs4be" | "ucs4" | "utf7" | "utf7imap" | "cesu8" => Err(Thrown::unsupported(format!(
            "a request body in charset {charset}"
        ))),
        canonical if canonical.starts_with("utf") => Err(unsupported_charset(charset)),
        _ => Err(Thrown::unsupported(format!(
            "a request body in charset {charset}"
        ))),
    }
}

/// `iconv.decode(body, charset)` (which also drops a leading byte order mark).
fn decode(body: &[u8], charset: &str) -> Result<JsString, Thrown> {
    known_charset(charset)?;
    let text = if charset == "iso-8859-1" {
        JsString::from_latin1(body)
    } else {
        JsString::from_utf8_lossy(body)
    };
    let units = text.units();
    Ok(match units.first() {
        Some(0xFEFF) => JsString::from_units(units[1..].to_vec()),
        _ => text,
    })
}

/// body-parser's strict JSON parser.
fn parse_json(text: &JsString) -> Result<Value, Thrown> {
    let units = text.units();
    let first = units
        .iter()
        .copied()
        .find(|&u| !matches!(u, 0x20 | 0x09 | 0x0A | 0x0D));
    let parsed = match first {
        Some(c) if c == u16::from(b'{') || c == u16::from(b'[') => json::parse(text),
        _ => Err(strict_violation(text, first)),
    };
    parsed.map_err(|message| Thrown::bad_request_message(Value::String(message)))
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

/// body-parser's urlencoded parser (`qs`): flat keys. Extended, a key with a bracket
/// nests (refused); not extended (qs's depth 0), a key stays whole unless it starts with
/// one (`[a]` is `a`, `[0]` an array: refused).
fn parse_urlencoded(
    text: &JsString,
    charset: &str,
    parameter_limit: f64,
    extended: bool,
) -> Result<Value, Thrown> {
    let units = text.units();
    if units.is_empty() {
        return Ok(Value::from_object(Object::new()));
    }
    let amp = u16::from(b'&');
    let count = units.iter().filter(|&&u| u == amp).count() + 1;
    if count as f64 > parameter_limit {
        return Err(Thrown::http_error(413, "too many parameters"));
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
        let bracket = u16::from(b'[');
        let nests = if extended {
            key.units().contains(&bracket)
        } else {
            key.units().first() == Some(&bracket)
        };
        if nests {
            return Err(Thrown::unsupported(if extended {
                "a urlencoded body with bracket keys (`a[b]=c`)".to_owned()
            } else {
                "a urlencoded body with a key that starts with a bracket (`[a]=b`)".to_owned()
            }));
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
    Ok(Value::from_object(body))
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

    fn request(content_type: &str, length: usize) -> RequestHead {
        RequestHead {
            method: "POST".to_owned(),
            original_url: "/".to_owned(),
            headers: vec![
                ("content-type".to_owned(), JsString::from(content_type)),
                (
                    "content-length".to_owned(),
                    JsString::from(length.to_string().as_str()),
                ),
            ],
            remote_address: None,
            absolute: None,
        }
    }

    fn with(parser: &Parser, content_type: &str, text: &str) -> Result<String, String> {
        match parser.run(&request(content_type, text.len()), text.as_bytes()) {
            Outcome::Skipped => Ok("undefined".to_owned()),
            Outcome::Parsed { body, .. } => Ok(json::stringify(&body)
                .unwrap()
                .map_or_else(|| "undefined".to_owned(), |s| s.to_string_lossy())),
            Outcome::Failed(thrown) => Err(thrown.describe()),
        }
    }

    /// Nest's default parsers: JSON, then urlencoded.
    fn body(content_type: &str, text: &str) -> Result<String, String> {
        let json = Parser::new(Kind::Json, false);
        match with(&json, content_type, text) {
            Ok(body) if body == "undefined" => {
                with(&Parser::new(Kind::Urlencoded, false), content_type, text)
            }
            other => other,
        }
    }

    #[test]
    fn options_and_limits() {
        let options = |entries: Vec<(&str, Value)>| Value::object(entries);
        let small = Parser::with_options(
            Kind::Json,
            &options(vec![("limit", Value::str("10b"))]),
            false,
        )
        .unwrap();
        assert!(
            with(&small, "application/json", "{\"a\":12345}")
                .unwrap_err()
                .starts_with("413")
        );
        assert_eq!(
            with(&small, "application/json", "{\"a\":1234}").as_deref(),
            Ok("{\"a\":1234}")
        );
        let loose = Parser::with_options(
            Kind::Json,
            &options(vec![("strict", Value::Bool(false))]),
            false,
        )
        .unwrap();
        assert_eq!(
            with(&loose, "application/json", "\"x\"").as_deref(),
            Ok("\"x\"")
        );
        let text = Parser::with_options(Kind::Text, &Value::Undefined, true).unwrap();
        assert_eq!(with(&text, "text/plain", "hi").as_deref(), Ok("\"hi\""));
        assert!(
            Parser::with_options(
                Kind::Json,
                &options(vec![("limit", Value::str("lots"))]),
                false
            )
            .is_err()
        );
        assert_eq!(bytes_parse(&Value::str("1kb")), Some(1024.0));
        assert_eq!(bytes_parse(&Value::str("1.5 MB")), Some(1_572_864.0));
        assert_eq!(bytes_parse(&Value::str("40b")), Some(40.0));
        assert_eq!(bytes_parse(&Value::str(" 7")), Some(7.0));
        assert_eq!(bytes_parse(&Value::Number(-1.0)), Some(-1.0));
        assert_eq!(bytes_parse(&Value::Bool(true)), None);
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
