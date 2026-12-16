//! cookie-parser 1.4.7 (`app.use(cookieParser(secret))`): `req.cookies` from the
//! `Cookie` header as `cookie` 0.7.2's `parse()` reads it, `req.signedCookies` (the
//! `s:` values that cookie-signature 1.0.6's `unsign()` accepts with one of the
//! secrets: HMAC-SHA256, base64 without padding), JSON cookies (`j:`), and
//! `req.secret`. The functions follow `cookie-parser/index.js` line by line.

use base64::Engine;
use hmac::{Hmac, Mac};
use sha2::Sha256;

use crate::{
    Thrown,
    js::{self, JsString, Object, Value, json},
};

/// What `cookieParser(secret)` was given.
#[derive(Clone, Debug)]
pub struct CookieParser {
    /// `!secret || Array.isArray(secret) ? (secret || []) : [secret]`
    secrets: Vec<JsString>,
}

impl CookieParser {
    /// `cookieParser(secret)`; the binary takes a string, an array of strings, or a
    /// falsy value (no secret). Another value makes `unsign()` throw a `TypeError` for
    /// every signed cookie, which is not reproduced.
    pub fn new(secret: Option<&Value>) -> Result<CookieParser, Thrown> {
        let refuse = || {
            Thrown::unsupported(
                "a secret of `cookieParser()` that is no string or array of strings (cookie-signature throws `TypeError: Secret string must be provided.` for every signed cookie then)"
                    .to_owned(),
            )
        };
        let secrets = match secret {
            None => Vec::new(),
            Some(value) if !value.truthy() => Vec::new(),
            Some(Value::String(secret)) => vec![secret.clone()],
            Some(Value::Array(items)) => items
                .borrow()
                .iter()
                .map(|item| match item {
                    Value::String(secret) => Ok(secret.clone()),
                    _ => Err(refuse()),
                })
                .collect::<Result<_, _>>()?,
            Some(_) => return Err(refuse()),
        };
        Ok(CookieParser { secrets })
    }

    /// The middleware on `req`, the request object the application's code sees.
    pub fn run(&self, req: &Value) -> Result<(), Thrown> {
        if js::get(req, "cookies")?.truthy() {
            return Ok(());
        }
        let headers = js::get(req, "headers")?;
        let cookies = js::get(&headers, "cookie")?;
        let secret = self
            .secrets
            .first()
            .map_or(Value::Undefined, |s| Value::String(s.clone()));
        js::set(req, "secret", secret)?;
        js::set(
            req,
            "cookies",
            Value::from_object(Object::with_null_prototype()),
        )?;
        js::set(
            req,
            "signedCookies",
            Value::from_object(Object::with_null_prototype()),
        )?;
        if !cookies.truthy() {
            return Ok(());
        }
        let Value::String(text) = cookies else {
            return Err(Thrown::unsupported(
                "a `Cookie` header that is no string".to_owned(),
            ));
        };
        let parsed = parse(text.units());
        if !self.secrets.is_empty() {
            let signed = signed_cookies(&parsed, &self.secrets);
            js::set(req, "signedCookies", json_cookies(signed))?;
        }
        js::set(req, "cookies", json_cookies(parsed))?;
        Ok(())
    }
}

fn is_ows(unit: u16) -> bool {
    unit == 0x20 || unit == 0x09
}

/// `cookie.parse(str)` of cookie 0.7.2 with its default `decode`.
pub fn parse(str: &[u16]) -> Value {
    let mut obj = Object::new();
    let len = str.len();
    if len < 2 {
        return Value::from_object(obj);
    }
    let index_of = |unit: u16, from: usize| {
        str[from.min(len)..]
            .iter()
            .position(|&u| u == unit)
            .map(|i| i + from)
    };
    let mut index = 0;
    while let Some(eq) = index_of(b'=' as u16, index) {
        let end = match index_of(b';' as u16, index) {
            None => len,
            Some(end) if eq > end => {
                // Backtrack on the semicolon before the `=`.
                index = str[..eq]
                    .iter()
                    .rposition(|&u| u == b';' as u16)
                    .map_or(0, |i| i + 1);
                continue;
            }
            Some(end) => end,
        };
        let key_start = start_index(str, index, eq);
        let key_end = end_index(str, eq, key_start);
        let key = JsString::from_units(str[key_start..key_end].to_vec());
        // `obj.__proto__ = string` changes nothing, and `hasOwnProperty` stays false.
        if obj.get(&key).is_none() && !key.eq_str("__proto__") {
            let mut value_start = start_index(str, eq + 1, end);
            let mut value_end = end_index(str, end, value_start);
            if str.get(value_start) == Some(&0x22)
                && value_end > 0
                && str.get(value_end - 1) == Some(&0x22)
            {
                value_start += 1;
                value_end -= 1;
            }
            let value = JsString::from_units(str[value_start..value_end.max(value_start)].to_vec());
            obj.set(key, Value::String(try_decode(value)));
        }
        index = end + 1;
        if index >= len {
            break;
        }
    }
    Value::from_object(obj)
}

fn start_index(str: &[u16], mut index: usize, max: usize) -> usize {
    loop {
        if !str.get(index).copied().is_some_and(is_ows) {
            return index;
        }
        index += 1;
        if index >= max {
            return max;
        }
    }
}

fn end_index(str: &[u16], mut index: usize, min: usize) -> usize {
    while index > min {
        index -= 1;
        if !is_ows(str[index]) {
            return index + 1;
        }
    }
    min
}

/// `decode()` inside `tryDecode()`: `decodeURIComponent` when there is a `%`, the
/// string itself when that throws.
fn try_decode(value: JsString) -> JsString {
    if !value.units().contains(&(b'%' as u16)) {
        return value;
    }
    js::uri::decode_uri_component(&value).unwrap_or(value)
}

/// `JSONCookie(str)`
fn json_cookie(value: &Value) -> Option<Value> {
    let Value::String(text) = value else {
        return None;
    };
    let units = text.units();
    if units.len() < 2 || units[0] != b'j' as u16 || units[1] != b':' as u16 {
        return None;
    }
    json::parse(&JsString::from_units(units[2..].to_vec())).ok()
}

/// `JSONCookies(obj)`: each value that parses to a truthy value is replaced.
fn json_cookies(obj: Value) -> Value {
    if let Value::Object(object) = &obj {
        let mut object = object.borrow();
        let keys: Vec<JsString> = object.entries().map(|(k, _)| k.clone()).collect();
        for key in keys {
            let parsed = object.get(&key).and_then(json_cookie);
            if let Some(value) = parsed.filter(Value::truthy) {
                object.set(key, value);
            }
        }
    }
    obj
}

/// `signedCookies(obj, secret)`: moves every `s:` value out of `obj` into a new object
/// without a prototype, unsigned (or `false`).
fn signed_cookies(obj: &Value, secrets: &[JsString]) -> Value {
    let mut ret = Object::with_null_prototype();
    if let Value::Object(object) = obj {
        let mut object = object.borrow();
        let keys: Vec<JsString> = object.entries().map(|(k, _)| k.clone()).collect();
        for key in keys {
            let Some(Value::String(value)) = object.get(&key).cloned() else {
                continue;
            };
            let units = value.units();
            if units.len() < 2 || units[0] != b's' as u16 || units[1] != b':' as u16 {
                continue;
            }
            let signed = JsString::from_units(units[2..].to_vec());
            let decoded = secrets
                .iter()
                .find_map(|secret| unsign(&signed, secret))
                .map_or(Value::Bool(false), Value::String);
            ret.set(key.clone(), decoded);
            object.remove(&key);
        }
    }
    Value::from_object(ret)
}

/// cookie-signature 1.0.6's `sign(val, secret)`.
pub fn sign(value: &JsString, secret: &JsString) -> JsString {
    let mut mac = Hmac::<Sha256>::new_from_slice(&secret.to_utf8()).expect("HMAC takes any key");
    mac.update(&value.to_utf8());
    let digest = base64::engine::general_purpose::STANDARD.encode(mac.finalize().into_bytes());
    let mut out = value.clone();
    out.push_str(".");
    out.push_str(digest.trim_end_matches('='));
    out
}

/// `unsign(val, secret)`: the value before the last `.` when the signature matches
/// (compared as the UTF-8 bytes Node hashes), else `None` (`false`).
pub fn unsign(value: &JsString, secret: &JsString) -> Option<JsString> {
    let units = value.units();
    // `val.slice(0, val.lastIndexOf('.'))`: without a `.`, all but the last unit.
    let cut = match units.iter().rposition(|&u| u == b'.' as u16) {
        Some(dot) => dot,
        None => units.len().saturating_sub(1),
    };
    let str = JsString::from_units(units[..cut].to_vec());
    let mac = sign(&str, secret);
    (mac.to_utf8() == value.to_utf8()).then_some(str)
}
