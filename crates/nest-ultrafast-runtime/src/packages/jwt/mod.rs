//! `@nestjs/jwt` 12.0.5: `JwtService`'s `sign`, `signAsync`, `verify`, `verifyAsync`
//! and `decode`, over jsonwebtoken 9.0.3 (and 9.0.2, whose `sign.js`, `verify.js` and
//! `decode.js` are the same) with the HMAC algorithms.
//!
//! **The service** ([`service`]) gets the module's options (`JWT_MODULE_OPTIONS`:
//! `register(options)`'s object or what `registerAsync()`'s factory returned, `{}`
//! when nothing provides them) and reads them on every call, as the package does:
//! `mergeJwtOptions` spreads the module's `signOptions`/`verifyOptions` under the
//! call's options (without `secret`, `privateKey`, `publicKey`), and the secret is the
//! call's `secret` (or `privateKey`/`publicKey`), else the module's.
//!
//! **jsonwebtoken** is reproduced in its order of checks, with its messages
//! ([`sign`], [`verify`], [`decode`]): a token is `base64url(JSON.stringify(header))`,
//! `.`, `base64url(JSON.stringify(payload))` (the header's text as latin1, the
//! payload's as UTF-8), `.` and the HMAC of those two parts; the payload is the
//! application's own properties, then `iat` (from the clock unless the payload has
//! one), `nbf`, `exp`, `aud`, `iss`, `sub` and `jti`; `expiresIn`/`notBefore` strings
//! are read by ms ([`ms`]). Errors are `Error`, `JsonWebTokenError`,
//! `TokenExpiredError` and `NotBeforeError` (`<name>: <message>`, the first line of
//! their stack), and V8's `SyntaxError` from `JSON.parse` of a token whose header says
//! `"typ":"JWT"` but whose payload is no JSON ([`crate::js::json::parse`] has V8's
//! messages).
//!
//! **Refused at run time** (a 500 and a log line, docs/diagnostics.md): a secret that
//! is a PEM key (`-----BEGIN`: Node would read an RSA or EC key from it) or no string
//! (a Buffer, a `KeyObject`), `secretOrKeyProvider`, the deprecated
//! `secretOrPrivateKey`, an `encoding` other than UTF-8, a `header` option that is no
//! plain object.

pub mod ms;

use std::sync::Arc;

use base64::Engine as _;
use hmac::{Hmac, Mac};

use crate::{
    Outcome,
    di::{self, Factory, Injected, Instance},
    exception::Thrown,
    js::{self, JsString, Object, TypeError, Value, json, number, promise::Promise},
    pipeline,
};

/// The `JwtService` of a module: dependency 0 is `JWT_MODULE_OPTIONS` (optional).
pub fn service() -> Factory {
    Factory::new(|deps: &[Injected]| {
        // `constructor(options = {})`
        let options = match deps.first() {
            Some(Injected::Value(Value::Undefined)) | None => Value::from_object(Object::new()),
            Some(Injected::Value(value)) => value.clone(),
            Some(Injected::Object { .. }) => {
                return Err(refuse("`JWT_MODULE_OPTIONS` provided by a class"));
            }
        };
        Ok(Arc::new(JwtService { options }) as Instance)
    })
    .dispatch(JwtService::dispatch)
}

/// `JwtService`: `this.options` is the module's options object.
pub struct JwtService {
    options: Value,
}

impl JwtService {
    /// Calls by name from translated code.
    pub fn dispatch(instance: &Instance, method: &str, args: Vec<Value>) -> Option<Outcome> {
        let this = instance.downcast_ref::<JwtService>()?;
        if let Err(refused) = super::refuse_functions(method, &args) {
            return Some(Err(refused));
        }
        let (first, options) = (di::arg(&args, 0), di::arg(&args, 1));
        Some(ported(match method {
            "sign" => this.sign(&first, &options),
            "signAsync" => this.sign_async(&first, &options),
            "verify" => this.verify(&first, &options),
            "verifyAsync" => this.verify_async(&first, &options),
            "decode" => decode(&first, &options),
            _ => return None,
        }))
    }

    /// `sign(payload, options)`
    pub fn sign(&self, payload: &Value, options: &Value) -> Outcome {
        let sign_options = self.merge(options, "signOptions")?;
        let secret = self.secret(options, "privateKey")?;
        string_payload_check(payload, &sign_options)?;
        sign(payload, &secret, &sign_options)
    }

    /// `signAsync(payload, options)`: the same checks, but jsonwebtoken's errors reject
    /// the promise.
    pub fn sign_async(&self, payload: &Value, options: &Value) -> Outcome {
        let sign_options = self.merge(options, "signOptions")?;
        let secret = self.secret(options, "privateKey")?;
        string_payload_check(payload, &sign_options)?;
        Ok(settled(ported(sign(payload, &secret, &sign_options))))
    }

    /// `verify(token, options)`
    pub fn verify(&self, token: &Value, options: &Value) -> Outcome {
        let verify_options = self.merge(options, "verifyOptions")?;
        let secret = self.secret(options, "publicKey")?;
        verify(token, &secret, &verify_options)
    }

    /// `verifyAsync(token, options)`
    pub fn verify_async(&self, token: &Value, options: &Value) -> Outcome {
        let verify_options = self.merge(options, "verifyOptions")?;
        let secret = self.secret(options, "publicKey")?;
        Ok(settled(ported(verify(token, &secret, &verify_options))))
    }

    /// `mergeJwtOptions({ ...options }, key)`: the call's options without its secrets,
    /// over the module's `signOptions` or `verifyOptions`.
    fn merge(&self, options: &Value, key: &str) -> Result<Value, Thrown> {
        let mut own = Object::new();
        match options {
            Value::Undefined | Value::Null => {}
            Value::Object(_) => js::spread_into(&mut own, options),
            _ => return Err(refuse("options of `JwtService` that are not an object")),
        }
        own.remove(&JsString::from("secret"));
        own.remove(&JsString::from(if key == "signOptions" {
            "privateKey"
        } else {
            "publicKey"
        }));
        let base = get(&self.options, key)?;
        let mut merged = Object::new();
        if base.truthy() {
            match base {
                Value::Object(_) => js::spread_into(&mut merged, &base),
                _ => return Err(refuse(&format!("a `{key}` option that is not an object"))),
            }
        }
        js::spread_into(&mut merged, &Value::from_object(own));
        Ok(Value::from_object(merged))
    }

    /// `getSecretKey(token, options, key, type)`: `options?.secret || options?.[key] ||
    /// this.options.secret || this.options[key]`.
    fn secret(&self, options: &Value, key: &str) -> Result<Value, Thrown> {
        if get(&self.options, "secretOrKeyProvider")?.truthy() {
            return Err(refuse("`secretOrKeyProvider` of @nestjs/jwt"));
        }
        let call = |name: &str| -> Result<Value, Thrown> {
            if options.is_nullish() {
                Ok(Value::Undefined)
            } else {
                get(options, name)
            }
        };
        let mut secret = Value::Undefined;
        for candidate in [
            call("secret")?,
            call(key)?,
            get(&self.options, "secret")?,
            get(&self.options, key)?,
        ] {
            secret = candidate;
            if secret.truthy() {
                break;
            }
        }
        if matches!(secret, Value::Promise(_)) {
            return Err(refuse("a secret that is a promise"));
        }
        // `overrideSecretFromOptions`: logs a deprecation warning, then uses it.
        if get(&self.options, "secretOrPrivateKey")?.truthy() {
            return Err(refuse(
                "the deprecated `secretOrPrivateKey` option of @nestjs/jwt",
            ));
        }
        Ok(secret)
    }
}

/// `Payload as string is not allowed with the following sign options: ...`
fn string_payload_check(payload: &Value, sign_options: &Value) -> Result<(), Thrown> {
    if !matches!(payload, Value::String(_)) {
        return Ok(());
    }
    let keys = keys(sign_options);
    if keys
        .iter()
        .any(|key| !key.eq_str("secret") && !key.eq_str("privateKey"))
    {
        let keys: Vec<String> = keys.iter().map(JsString::to_string_lossy).collect();
        return Err(error(&format!(
            "Payload as string is not allowed with the following sign options: {}",
            keys.join(", ")
        )));
    }
    Ok(())
}

/// What jsonwebtoken (and @nestjs/jwt) throw: every error text of this module is
/// jsonwebtoken's, V8's `TypeError`s and `SyntaxError`s on its code paths included, as
/// `tests/jwt.rs` compares them with Node, so a caught one reads exactly.
pub fn ported(result: Outcome) -> Outcome {
    result.map_err(Thrown::exactly)
}

fn settled(result: Outcome) -> Value {
    Value::Promise(Promise::settled(result))
}

/// A refusal: Node would answer something the binary does not reproduce.
fn refuse(what: &str) -> Thrown {
    Thrown::unsupported(what.to_owned())
}

/// `new Error(message)`
fn error(message: &str) -> Thrown {
    Thrown::exact_error(format!("Error: {message}"))
}

/// `new JsonWebTokenError(message)`
fn jwt_error(message: &str) -> Thrown {
    Thrown::exact_error(format!("JsonWebTokenError: {message}"))
}

/// `value[key]`
fn get(value: &Value, key: &str) -> Result<Value, Thrown> {
    match value {
        Value::Object(_) => js::get(value, key),
        other => Ok(other.get(&JsString::from(key))?),
    }
}

fn set(object: &Value, key: &str, value: Value) -> Result<(), Thrown> {
    js::set(object, key, value)
}

/// `Object.keys(value)` of an object (own enumerable string keys, in order).
fn keys(value: &Value) -> Vec<JsString> {
    match value {
        Value::Object(object) => object.borrow().entries().map(|(k, _)| k.clone()).collect(),
        _ => Vec::new(),
    }
}

/// `typeof value`
fn type_of(value: &Value) -> &'static str {
    match value {
        Value::Undefined => "undefined",
        Value::Bool(_) => "boolean",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Null
        | Value::Array(_)
        | Value::Object(_)
        | Value::Promise(_)
        | Value::Observable(_) => "object",
    }
}

/// lodash's `isPlainObject`: an object whose prototype is `Object.prototype` or `null`.
fn is_plain_object(value: &Value) -> bool {
    match value {
        Value::Object(object) => {
            let object = object.borrow();
            object.class_name().is_none()
                && !object.has_bare_prototype()
                && object.thrown().is_none()
                && object.response_request().is_none()
        }
        _ => false,
    }
}

/// lodash's `isInteger`: a finite number without a fraction.
fn is_integer(value: &Value) -> bool {
    matches!(value, Value::Number(n) if n.is_finite() && n.trunc() == *n)
}

fn now_seconds() -> f64 {
    match pipeline::date_now() {
        Value::Number(ms) => (ms / 1000.0).floor(),
        _ => 0.0,
    }
}

/// `String.prototype.trim()`'s white space and line terminators.
fn is_js_space(unit: u16) -> bool {
    matches!(
        unit,
        0x09..=0x0D
            | 0x20
            | 0xA0
            | 0x1680
            | 0x2000..=0x200A
            | 0x2028
            | 0x2029
            | 0x202F
            | 0x205F
            | 0x3000
            | 0xFEFF
    )
}

fn trim_is_empty(text: &JsString) -> bool {
    text.units().iter().all(|&u| is_js_space(u))
}

/// `ToString` the way `Array.prototype.join` does for its elements.
fn join(items: &[Value], separator: &str) -> Result<String, Thrown> {
    let mut parts = Vec::new();
    for item in items {
        parts.push(if item.is_nullish() {
            String::new()
        } else {
            item.to_js_string()?.to_string_lossy()
        });
    }
    Ok(parts.join(separator))
}

/// The array's items, or the value as a list of one.
fn as_list(value: &Value) -> Vec<Value> {
    match value {
        Value::Array(items) => items.borrow().clone(),
        other => vec![other.clone()],
    }
}

/// What a secret is to Node's `createPrivateKey`/`createPublicKey` and then
/// `createSecretKey`.
enum Material {
    /// `null` or `undefined`: no key at all.
    None,
    /// A secret key with these bytes (a string's UTF-8).
    Secret(Vec<u8>),
    /// Neither function accepts it: `... is not valid key material`.
    Invalid,
}

fn key_material(secret: &Value) -> Result<Material, Thrown> {
    match secret {
        Value::Undefined | Value::Null => Ok(Material::None),
        Value::String(text) => {
            if text.to_string_lossy().contains("-----BEGIN") {
                return Err(refuse(
                    "a PEM key as the secret of @nestjs/jwt (only HMAC secrets are supported)",
                ));
            }
            Ok(Material::Secret(text.to_utf8()))
        }
        Value::Number(_) | Value::Bool(_) => Ok(Material::Invalid),
        _ => Err(refuse("a secret of @nestjs/jwt that is no string")),
    }
}

/// `secretOrKey.type` of a key that is `null` or `undefined`.
fn missing_key_type(secret: &Value) -> Thrown {
    let of = if matches!(secret, Value::Null) {
        "null"
    } else {
        "undefined"
    };
    TypeError(format!("Cannot read properties of {of} (reading 'type')")).into()
}

/// `header.alg` as a string; any other value makes jsonwebtoken's
/// `header.alg.startsWith('HS')` throw V8's TypeError.
fn header_alg(header: &Value) -> Result<String, Thrown> {
    match get(header, "alg")? {
        Value::String(alg) => Ok(alg.to_string_lossy()),
        Value::Undefined => Err(TypeError(
            "Cannot read properties of undefined (reading 'startsWith')".to_owned(),
        )
        .into()),
        Value::Null => Err(TypeError(
            "Cannot read properties of null (reading 'startsWith')".to_owned(),
        )
        .into()),
        _ => Err(TypeError("header.alg.startsWith is not a function".to_owned()).into()),
    }
}

fn is_asymmetric(alg: &str) -> bool {
    ["RS", "PS", "ES"].iter().any(|p| alg.starts_with(p))
}

const SUPPORTED_ALGS: [&str; 13] = [
    "RS256", "RS384", "RS512", "PS256", "PS384", "PS512", "ES256", "ES384", "ES512", "HS256",
    "HS384", "HS512", "none",
];

/// jwa's signer of `alg` with a secret key: the base64url HMAC, `''` for `none`.
fn jwa_sign(alg: &str, key: Option<&[u8]>, input: &[u8]) -> Result<String, Thrown> {
    let hmac = |key: &[u8]| -> Option<Vec<u8>> {
        Some(match alg {
            "HS256" => Hmac::<sha2::Sha256>::new_from_slice(key)
                .ok()?
                .chain_update(input)
                .finalize()
                .into_bytes()
                .to_vec(),
            "HS384" => Hmac::<sha2::Sha384>::new_from_slice(key)
                .ok()?
                .chain_update(input)
                .finalize()
                .into_bytes()
                .to_vec(),
            "HS512" => Hmac::<sha2::Sha512>::new_from_slice(key)
                .ok()?
                .chain_update(input)
                .finalize()
                .into_bytes()
                .to_vec(),
            _ => return None,
        })
    };
    match (alg, key) {
        ("none", _) => Ok(String::new()),
        ("HS256" | "HS384" | "HS512", Some(key)) => hmac(key)
            .map(|mac| base64url(&mac))
            .ok_or_else(|| refuse("an HMAC key")),
        // jwa 1.4 (under jsonwebtoken 9.0.2's jws 3) reads the algorithm case-insensitively
        // (`hs256` signs as HS256), jwa 2 (9.0.3) throws: refused, so that both floors answer
        // alike.
        _ if is_algorithm_ignoring_case(alg) && !SUPPORTED_ALGS.contains(&alg) => Err(refuse(&format!(
            "the JWT algorithm {alg:?} (jwa 1 and 2 read its case differently)"
        ))),
        // `jwa(algorithm)` of an algorithm it does not know: `typeError(MSG_INVALID_ALGORITHM,
        // algorithm)` (util.format's `%s` of a string is the string).
        _ if !is_asymmetric(alg) || !matches!(&alg[2..], "256" | "384" | "512") => Err(TypeError(format!(
            "\"{alg}\" is not a valid algorithm.\n  Supported algorithms are:\n  \"HS256\", \"HS384\", \"HS512\", \"RS256\", \"RS384\", \"RS512\", \"PS256\", \"PS384\", \"PS512\", \"ES256\", \"ES384\", \"ES512\" and \"none\"."
        ))
        .into()),
        _ => Err(refuse(&format!("the JWT algorithm {alg} with a key"))),
    }
}

/// jwa 1.4's `/^(RS|PS|ES|HS)(256|384|512)$|^(none)$/i`.
fn is_algorithm_ignoring_case(alg: &str) -> bool {
    let upper = alg.to_ascii_uppercase();
    upper == "NONE"
        || (["RS", "PS", "ES", "HS"]
            .iter()
            .any(|p| upper.starts_with(p))
            && matches!(upper.get(2..), Some("256" | "384" | "512")))
}

fn base64url(bytes: &[u8]) -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

/// `Buffer.from(text, 'base64')` of base64url text (the only characters a JWS has):
/// four characters are three bytes, a last group of two or three characters one or two
/// bytes, a last single character nothing.
fn base64_decode(text: &[u16]) -> Vec<u8> {
    let sextet = |u: u16| -> u32 {
        match u {
            0x41..=0x5A => u32::from(u - 0x41),
            0x61..=0x7A => u32::from(u - 0x61) + 26,
            0x30..=0x39 => u32::from(u - 0x30) + 52,
            0x2D | 0x2B => 62,
            _ => 63,
        }
    };
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    for chunk in text.chunks(4) {
        let mut bits = 0u32;
        for (i, &u) in chunk.iter().enumerate() {
            bits |= sextet(u) << (18 - 6 * i);
        }
        let bytes = [(bits >> 16) as u8, (bits >> 8) as u8, bits as u8];
        out.extend_from_slice(&bytes[..chunk.len().saturating_sub(1)]);
    }
    out
}

/// `toString(obj)` of jws: a string as it is, a number by `toString()`, anything else
/// by `JSON.stringify()`.
fn jws_text(value: &Value) -> Result<Option<JsString>, Thrown> {
    Ok(match value {
        Value::String(text) => Some(text.clone()),
        Value::Number(n) => Some(JsString::from(number::to_string(*n))),
        other => json::stringify(other)?,
    })
}

/// lodash's validators of jsonwebtoken's `sign_options_schema`, with their messages.
fn validate_options(options: &Value) -> Result<(), Thrown> {
    if !is_plain_object(options) {
        return Err(error("Expected \"options\" to be a plain object."));
    }
    for key in keys(options) {
        let name = key.to_string_lossy();
        let value = get(options, &name)?;
        let string = matches!(value, Value::String(_));
        let boolean = matches!(value, Value::Bool(_));
        let (valid, message) = match name.as_str() {
            "expiresIn" => (
                is_integer(&value) || (string && value.truthy()),
                "\"expiresIn\" should be a number of seconds or string representing a timespan",
            ),
            "notBefore" => (
                is_integer(&value) || (string && value.truthy()),
                "\"notBefore\" should be a number of seconds or string representing a timespan",
            ),
            "audience" => (
                string || matches!(value, Value::Array(_)),
                "\"audience\" must be a string or array",
            ),
            "algorithm" => (
                matches!(&value, Value::String(s) if SUPPORTED_ALGS.iter().any(|a| s.eq_str(a))),
                "\"algorithm\" must be a valid string enum value",
            ),
            "header" => (is_plain_object(&value), "\"header\" must be an object"),
            "encoding" => (string, "\"encoding\" must be a string"),
            "issuer" => (string, "\"issuer\" must be a string"),
            "subject" => (string, "\"subject\" must be a string"),
            "jwtid" => (string, "\"jwtid\" must be a string"),
            "noTimestamp" => (boolean, "\"noTimestamp\" must be a boolean"),
            "keyid" => (string, "\"keyid\" must be a string"),
            "mutatePayload" => (boolean, "\"mutatePayload\" must be a boolean"),
            "allowInsecureKeySizes" => (boolean, "\"allowInsecureKeySizes\" must be a boolean"),
            "allowInvalidAsymmetricKeyTypes" => (
                boolean,
                "\"allowInvalidAsymmetricKeyTypes\" must be a boolean",
            ),
            _ => {
                return Err(error(&format!("\"{name}\" is not allowed in \"options\"")));
            }
        };
        if !valid {
            return Err(error(message));
        }
    }
    Ok(())
}

/// jsonwebtoken's `timespan(time, iat)`: seconds since the epoch, or `None`.
fn timespan(time: &Value, iat: &Value) -> Result<Option<f64>, Thrown> {
    let timestamp = match iat {
        Value::Number(n) if iat.truthy() => *n,
        other if other.truthy() => other.to_number()?,
        _ => now_seconds(),
    };
    Ok(match time {
        Value::String(text) if text.is_empty() => {
            return Err(error(
                "val is not a non-empty string or a valid number. val=\"\"",
            ));
        }
        Value::String(text) => ms::parse(text).map(|ms| (timestamp + ms / 1000.0).floor()),
        Value::Number(n) => Some(timestamp + n),
        _ => None,
    })
}

const OPTIONS_FOR_OBJECTS: [&str; 7] = [
    "expiresIn",
    "notBefore",
    "noTimestamp",
    "audience",
    "issuer",
    "subject",
    "jwtid",
];

const OPTIONS_TO_PAYLOAD: [(&str, &str); 4] = [
    ("audience", "aud"),
    ("issuer", "iss"),
    ("subject", "sub"),
    ("jwtid", "jti"),
];

/// jsonwebtoken's `sign(payload, secretOrPrivateKey, options)`.
pub fn sign(payload: &Value, secret: &Value, options: &Value) -> Outcome {
    let options = if options.truthy() {
        options.clone()
    } else {
        Value::from_object(Object::new())
    };
    let opt = |key: &str| get(&options, key);
    let is_object = type_of(payload) == "object";
    let algorithm = opt("algorithm")?;
    let header = Value::object(vec![
        (
            "alg",
            if algorithm.truthy() {
                algorithm.clone()
            } else {
                Value::str("HS256")
            },
        ),
        (
            "typ",
            if is_object {
                Value::str("JWT")
            } else {
                Value::Undefined
            },
        ),
        ("kid", opt("keyid")?),
    ]);
    match opt("header")? {
        Value::Undefined | Value::Null => {}
        extra if is_plain_object(&extra) => {
            js::object_assign(&header, &[extra])?;
        }
        _ => return Err(refuse("a `header` sign option that is no plain object")),
    }
    if !secret.truthy() && !algorithm.strict_equals(&Value::str("none")) {
        return Err(error("secretOrPrivateKey must have a value"));
    }
    let key = match key_material(secret)? {
        Material::None => None,
        Material::Secret(bytes) => Some(bytes),
        Material::Invalid => return Err(error("secretOrPrivateKey is not valid key material")),
    };
    let alg = header_alg(&header)?;
    if alg.starts_with("HS") {
        if key.is_none() {
            return Err(missing_key_type(secret));
        }
    } else if is_asymmetric(&alg) {
        return Err(match key {
            None => missing_key_type(secret),
            Some(_) => error(&format!(
                "secretOrPrivateKey must be an asymmetric key when using {alg}"
            )),
        });
    }
    let mut payload = payload.clone();
    if matches!(payload, Value::Undefined) {
        return Err(error("payload is required"));
    } else if is_object {
        if !is_plain_object(&payload) {
            return Err(error("Expected \"payload\" to be a plain object."));
        }
        for key in keys(&payload) {
            for claim in ["iat", "exp", "nbf"] {
                if key.eq_str(claim) && !matches!(get(&payload, claim)?, Value::Number(_)) {
                    return Err(error(&format!("\"{claim}\" should be a number of seconds")));
                }
            }
        }
        if !opt("mutatePayload")?.truthy() {
            let mut copy = Object::new();
            js::spread_into(&mut copy, &payload);
            payload = Value::from_object(copy);
        }
    } else {
        let mut invalid = Vec::new();
        for name in OPTIONS_FOR_OBJECTS {
            if !matches!(opt(name)?, Value::Undefined) {
                invalid.push(name);
            }
        }
        if !invalid.is_empty() {
            return Err(error(&format!(
                "invalid {} option for {} payload",
                invalid.join(","),
                type_of(&payload)
            )));
        }
    }
    if !matches!(get(&payload, "exp")?, Value::Undefined)
        && !matches!(opt("expiresIn")?, Value::Undefined)
    {
        return Err(error(
            "Bad \"options.expiresIn\" option the payload already has an \"exp\" property.",
        ));
    }
    if !matches!(get(&payload, "nbf")?, Value::Undefined)
        && !matches!(opt("notBefore")?, Value::Undefined)
    {
        return Err(error(
            "Bad \"options.notBefore\" option the payload already has an \"nbf\" property.",
        ));
    }
    validate_options(&options)?;
    // `validateAsymmetricKey()` returns at once for a secret key.
    let iat = get(&payload, "iat")?;
    let timestamp = if iat.truthy() {
        iat
    } else {
        Value::Number(now_seconds())
    };
    if opt("noTimestamp")?.truthy() {
        if let Value::Object(object) = &payload {
            object.borrow().remove(&JsString::from("iat"));
        }
    } else if is_object {
        set(&payload, "iat", timestamp.clone())?;
    }
    for (name, claim) in [("notBefore", "nbf"), ("expiresIn", "exp")] {
        let value = opt(name)?;
        if matches!(value, Value::Undefined) || (claim == "exp" && !is_object) {
            continue;
        }
        let at = timespan(&value, &timestamp)?;
        set(&payload, claim, at.map_or(Value::Undefined, Value::Number))?;
        if at.is_none() {
            return Err(error(&format!(
                "\"{name}\" should be a number of seconds or string representing a timespan eg: \"1d\", \"20h\", 60"
            )));
        }
    }
    for (name, claim) in OPTIONS_TO_PAYLOAD {
        let value = opt(name)?;
        if matches!(value, Value::Undefined) {
            continue;
        }
        if !matches!(get(&payload, claim)?, Value::Undefined) {
            return Err(error(&format!(
                "Bad \"options.{name}\" option. The payload already has an \"{claim}\" property."
            )));
        }
        set(&payload, claim, value)?;
    }
    let encoding = opt("encoding")?;
    if encoding.truthy() && !encoding.strict_equals(&Value::str("utf8")) {
        return Err(refuse("an `encoding` sign option other than \"utf8\""));
    }
    // jws: `base64url(toString(header), 'binary')`, `base64url(toString(payload), 'utf8')`
    let header_text = jws_text(&header)?.unwrap_or_default();
    let latin1: Vec<u8> = header_text.units().iter().map(|&u| u as u8).collect();
    let Some(payload_text) = jws_text(&payload)? else {
        return Err(refuse(
            "a JWT payload that JSON.stringify() turns into `undefined`",
        ));
    };
    let secured = format!(
        "{}.{}",
        base64url(&latin1),
        base64url(&payload_text.to_utf8())
    );
    let signature = jwa_sign(&alg, key.as_deref(), secured.as_bytes())?;
    Ok(Value::str(&format!("{secured}.{signature}")))
}

/// What jws's `decode()` finds in a token: the header, the payload (parsed as JSON when
/// the header says `typ: 'JWT'` or `json` is asked for) and the signature part. `None`
/// when the text is no JWS.
struct Decoded {
    header: Value,
    payload: Value,
    signature: JsString,
}

/// `JSON.parse(text)`, throwing V8's `SyntaxError`.
fn json_parse(text: &JsString) -> Result<Value, Thrown> {
    json::parse(text).map_err(|message| Thrown::error(format!("SyntaxError: {message}")))
}

/// jws's `/^[a-zA-Z0-9\-_]+?\.[a-zA-Z0-9\-_]+?\.([a-zA-Z0-9\-_]+)?$/`, as the three parts.
fn jws_parts(units: &[u16]) -> Option<[&[u16]; 3]> {
    let allowed = |u: &u16| {
        u8::try_from(*u).is_ok_and(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    };
    let mut parts = units.split(|&u| u == 0x2e);
    let (a, b, c) = (parts.next()?, parts.next()?, parts.next()?);
    let ok = parts.next().is_none()
        && !a.is_empty()
        && !b.is_empty()
        && [a, b, c].iter().all(|part| part.iter().all(allowed));
    ok.then_some([a, b, c])
}

fn jws_decode(text: &JsString, json: bool) -> Result<Option<Decoded>, Thrown> {
    let Some([header, payload, signature]) = jws_parts(text.units()) else {
        return Ok(None);
    };
    // `safeJsonParse(Buffer.from(header, 'base64').toString('binary'))`
    let Ok(header) = json::parse(&JsString::from_latin1(&base64_decode(header))) else {
        return Ok(None);
    };
    if !header.truthy() {
        return Ok(None);
    }
    let text = JsString::from_utf8_lossy(&base64_decode(payload));
    let payload = if get(&header, "typ")?.strict_equals(&Value::str("JWT")) || json {
        json_parse(&text)?
    } else {
        Value::String(text)
    };
    Ok(Some(Decoded {
        header,
        payload,
        signature: JsString::from_units(signature.to_vec()),
    }))
}

/// jsonwebtoken's `decode(jwt, options)`: the payload (parsed if it is a JSON object or
/// array), `{ header, payload, signature }` with `complete: true`, or `null`.
pub fn decode(token: &Value, options: &Value) -> Outcome {
    let options = if options.truthy() {
        options.clone()
    } else {
        Value::from_object(Object::new())
    };
    // jws's `toString(jwsSig)`: only a string can match the expression; anything else is
    // turned into text first (which may throw), then never matches.
    let text = match token {
        Value::String(text) => text.clone(),
        other => {
            jws_text(other)?;
            return Ok(Value::Null);
        }
    };
    let Some(decoded) = jws_decode(&text, get(&options, "json")?.truthy())? else {
        return Ok(Value::Null);
    };
    let payload = parse_payload(decoded.payload);
    if get(&options, "complete")?.strict_equals(&Value::Bool(true)) {
        return Ok(complete(decoded.header, payload, decoded.signature));
    }
    Ok(payload)
}

/// A payload that is still text: the object or array it is as JSON, else the text.
fn parse_payload(payload: Value) -> Value {
    if let Value::String(text) = &payload
        && let Ok(parsed @ (Value::Object(_) | Value::Array(_))) = json::parse(text)
    {
        return parsed;
    }
    payload
}

fn complete(header: Value, payload: Value, signature: JsString) -> Value {
    Value::object(vec![
        ("header", header),
        ("payload", payload),
        ("signature", Value::String(signature)),
    ])
}

const HS_ALGS: [&str; 3] = ["HS256", "HS384", "HS512"];

/// jsonwebtoken's `verify(jwtString, secretOrPublicKey, options)`: what it returns, or
/// throws (its `done` throws the error it is given).
pub fn verify(token: &Value, secret: &Value, options: &Value) -> Outcome {
    verify_callback(token, secret, options)?
}

/// `done(err)`: an error jsonwebtoken passes to the callback.
fn done(error: Thrown) -> Result<Outcome, Thrown> {
    Ok(Err(error))
}

/// jsonwebtoken's `verify(jwtString, secretOrPublicKey, options, callback)`: `Ok` with
/// what it passes to the callback (`done(err)` or `done(null, payload)`), `Err` with what
/// it throws past the callback: V8's errors of code outside its `try` blocks (only the
/// decoding, `validateAsymmetricKey` and `jws.verify` are inside one), such as the
/// `TypeError` of `payload.nbf` when the payload is JSON `null`.
pub fn verify_callback(token: &Value, secret: &Value, options: &Value) -> Result<Outcome, Thrown> {
    let options = if options.truthy() {
        options.clone()
    } else {
        Value::from_object(Object::new())
    };
    let opt = |key: &str| get(&options, key);
    let clock = opt("clockTimestamp")?;
    if clock.truthy() && !matches!(clock, Value::Number(_)) {
        return done(jwt_error("clockTimestamp must be a number"));
    }
    let nonce = opt("nonce")?;
    if !matches!(nonce, Value::Undefined)
        && !matches!(&nonce, Value::String(text) if !trim_is_empty(text))
    {
        return done(jwt_error("nonce must be a non-empty string"));
    }
    let types = opt("allowInvalidAsymmetricKeyTypes")?;
    if !matches!(types, Value::Undefined | Value::Bool(_)) {
        return done(jwt_error(
            "allowInvalidAsymmetricKeyTypes must be a boolean",
        ));
    }
    let clock = match clock {
        Value::Number(n) if n != 0.0 && !n.is_nan() => n,
        _ => now_seconds(),
    };
    if !token.truthy() {
        return done(jwt_error("jwt must be provided"));
    }
    let Value::String(text) = token else {
        return done(jwt_error("jwt must be a string"));
    };
    let parts: Vec<&[u16]> = text.units().split(|&u| u == 0x2e).collect();
    if parts.len() != 3 {
        return done(jwt_error("jwt malformed"));
    }
    // `try { decode(jwtString, { complete: true }) } catch (err) { return done(err) }`
    let decoded = match jws_decode(text, false) {
        Ok(Some(decoded)) => decoded,
        Ok(None) => return done(jwt_error("invalid token")),
        Err(thrown) => return done(thrown),
    };
    let payload = parse_payload(decoded.payload);
    let has_signature = !trim_is_empty(&JsString::from_units(parts[2].to_vec()));
    if !has_signature && secret.truthy() {
        return done(jwt_error("jwt signature is required"));
    }
    if has_signature && !secret.truthy() {
        return done(jwt_error("secret or public key must be provided"));
    }
    let algorithms = opt("algorithms")?;
    if !has_signature && !algorithms.truthy() {
        return done(jwt_error(
            "please specify \"none\" in \"algorithms\" to verify unsigned tokens",
        ));
    }
    let key = match key_material(secret)? {
        Material::None => None,
        Material::Secret(bytes) => Some(bytes),
        Material::Invalid => return done(jwt_error("secretOrPublicKey is not valid key material")),
    };
    let header_alg_value = get(&decoded.header, "alg")?;
    let listed = if algorithms.truthy() {
        match &algorithms {
            Value::Array(items) => items
                .borrow()
                .iter()
                .any(|item| item.strict_equals(&header_alg_value)),
            Value::String(list) => {
                let needle = header_alg_value.to_js_string()?;
                let (haystack, needle) = (list.units(), needle.units());
                needle.is_empty() || haystack.windows(needle.len()).any(|w| w == needle)
            }
            _ => return Err(refuse("an `algorithms` verify option that is no array")),
        }
    } else {
        // Only reached with a secret: a secret key's algorithms.
        HS_ALGS
            .iter()
            .any(|alg| header_alg_value.strict_equals(&Value::str(alg)))
    };
    if !listed {
        return done(jwt_error("invalid algorithm"));
    }
    let alg = header_alg(&decoded.header)?;
    if alg.starts_with("HS") {
        if key.is_none() {
            return Err(missing_key_type(secret));
        }
    } else if is_asymmetric(&alg) {
        return match key {
            None => Err(missing_key_type(secret)),
            Some(_) => done(jwt_error(&format!(
                "secretOrPublicKey must be an asymmetric key when using {alg}"
            ))),
        };
    }
    // jws.verify(): jwa's verifier compares the base64url text of the HMAC.
    let mut secured: Vec<u8> = parts[0].iter().map(|&u| u as u8).collect();
    secured.push(b'.');
    secured.extend(parts[1].iter().map(|&u| u as u8));
    // `try { valid = jws.verify(...) } catch (e) { return done(e) }`
    let expected = match jwa_sign(&alg, key.as_deref(), &secured) {
        Ok(expected) => expected,
        Err(thrown) => return done(thrown),
    };
    let signature: Vec<u8> = parts[2].iter().map(|&u| u as u8).collect();
    let valid = if expected.is_empty() {
        signature.is_empty()
    } else {
        constant_time_equal(&signature, expected.as_bytes())
    };
    if !valid {
        return done(jwt_error("invalid signature"));
    }
    let tolerance = || -> Result<f64, Thrown> {
        match opt("clockTolerance")? {
            value if !value.truthy() => Ok(0.0),
            Value::Number(n) => Ok(n),
            _ => Err(refuse("a `clockTolerance` verify option that is no number")),
        }
    };
    let nbf = get(&payload, "nbf")?;
    if !matches!(nbf, Value::Undefined) && !opt("ignoreNotBefore")?.truthy() {
        let Value::Number(nbf) = nbf else {
            return done(jwt_error("invalid nbf value"));
        };
        if nbf > clock + tolerance()? {
            // `new NotBeforeError('jwt not active', new Date(payload.nbf * 1000))`
            return done(
                Thrown::exact_error("NotBeforeError: jwt not active")
                    .showing("date", js::date::inspect(nbf * 1000.0)),
            );
        }
    }
    let exp = get(&payload, "exp")?;
    if !matches!(exp, Value::Undefined) && !opt("ignoreExpiration")?.truthy() {
        let Value::Number(exp) = exp else {
            return done(jwt_error("invalid exp value"));
        };
        if clock >= exp + tolerance()? {
            // `new TokenExpiredError('jwt expired', new Date(payload.exp * 1000))`
            return done(
                Thrown::exact_error("TokenExpiredError: jwt expired")
                    .showing("expiredAt", js::date::inspect(exp * 1000.0)),
            );
        }
    }
    let audience = opt("audience")?;
    if audience.truthy() {
        let audiences = as_list(&audience);
        let target = as_list(&get(&payload, "aud")?);
        let matched = target
            .iter()
            .any(|t| audiences.iter().any(|a| a.strict_equals(t)));
        if !matched {
            return done(jwt_error(&format!(
                "jwt audience invalid. expected: {}",
                join(&audiences, " or ")?
            )));
        }
    }
    let issuer = opt("issuer")?;
    if issuer.truthy() {
        let iss = get(&payload, "iss")?;
        let invalid = match &issuer {
            Value::String(_) => !iss.strict_equals(&issuer),
            Value::Array(items) => !items.borrow().iter().any(|i| i.strict_equals(&iss)),
            _ => false,
        };
        if invalid {
            return done(jwt_error(&format!(
                "jwt issuer invalid. expected: {}",
                issuer.to_js_string()?
            )));
        }
    }
    for (name, claim) in [("subject", "sub"), ("jwtid", "jti"), ("nonce", "nonce")] {
        let wanted = opt(name)?;
        if wanted.truthy() && !get(&payload, claim)?.strict_equals(&wanted) {
            return done(jwt_error(&format!(
                "jwt {name} invalid. expected: {}",
                wanted.to_js_string()?
            )));
        }
    }
    let max_age = opt("maxAge")?;
    if max_age.truthy() {
        let iat = get(&payload, "iat")?;
        if !matches!(iat, Value::Number(_)) {
            return done(jwt_error("iat required when maxAge is specified"));
        }
        let Some(limit) = timespan(&max_age, &iat)? else {
            return done(jwt_error(
                "\"maxAge\" should be a number of seconds or string representing a timespan eg: \"1d\", \"20h\", 60",
            ));
        };
        if clock >= limit + tolerance()? {
            // `new TokenExpiredError('maxAge exceeded', new Date(maxAgeTimestamp * 1000))`
            return done(
                Thrown::exact_error("TokenExpiredError: maxAge exceeded")
                    .showing("expiredAt", js::date::inspect(limit * 1000.0)),
            );
        }
    }
    if opt("complete")?.strict_equals(&Value::Bool(true)) {
        return Ok(Ok(complete(decoded.header, payload, decoded.signature)));
    }
    Ok(Ok(payload))
}

/// `crypto.timingSafeEqual` after the length check.
fn constant_time_equal(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> Value {
        json::parse(&JsString::from(text)).unwrap()
    }

    fn text(value: &Value) -> String {
        match value {
            Value::String(s) => s.to_string_lossy(),
            other => json::stringify(other).unwrap().unwrap().to_string_lossy(),
        }
    }

    #[test]
    fn signs_like_jsonwebtoken() {
        // jsonwebtoken.sign({ sub: '1', iat: 1700000000 }, 'secret', { expiresIn: '1h' })
        let token = sign(
            &parse(r#"{"sub":"1","iat":1700000000}"#),
            &Value::str("secret"),
            &parse(r#"{"expiresIn":"1h"}"#),
        )
        .unwrap();
        assert_eq!(
            text(&token),
            "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.eyJzdWIiOiIxIiwiaWF0IjoxNzAwMDAwMDAwLCJleHAiOjE3MDAwMDM2MDB9.zePq4i67XxlNbUYpEYtptPYfJqmR07qLJyNai_BeLY8"
        );
        let verified = verify(
            &token,
            &Value::str("secret"),
            &parse(r#"{"clockTimestamp":1700000001}"#),
        )
        .unwrap();
        assert_eq!(
            text(&verified),
            r#"{"sub":"1","iat":1700000000,"exp":1700003600}"#
        );
        let expired = verify(
            &token,
            &Value::str("secret"),
            &parse(r#"{"clockTimestamp":1700003600}"#),
        );
        assert!(
            matches!(expired, Err(Thrown::Error(t)) if t.text() == "TokenExpiredError: jwt expired")
        );
        let wrong = verify(&token, &Value::str("other"), &Value::Undefined);
        assert!(
            matches!(wrong, Err(Thrown::Error(t)) if t.text() == "JsonWebTokenError: invalid signature")
        );
    }

    #[test]
    fn an_algorithm_whose_case_jwa_versions_read_differently_is_refused() {
        let signed = sign(
            &parse(r#"{"iat":1700000000}"#),
            &Value::str("s"),
            &parse(r#"{"header":{"alg":"hs256"}}"#),
        );
        assert!(matches!(signed, Err(Thrown::Unsupported(_))));
        let hs1 = sign(
            &parse(r#"{"iat":1700000000}"#),
            &Value::str("s"),
            &parse(r#"{"header":{"alg":"HS1"}}"#),
        );
        assert!(
            matches!(hs1, Err(Thrown::Error(t)) if t.text().starts_with("TypeError: \"HS1\" is not a valid algorithm."))
        );
    }

    #[test]
    fn base64_decodes_like_buffer() {
        let decode = |s: &str| base64_decode(&s.encode_utf16().collect::<Vec<_>>());
        assert_eq!(decode("YQ"), b"a");
        assert_eq!(decode("YWI"), b"ab");
        assert_eq!(decode("YWJj"), b"abc");
        assert_eq!(decode("Y"), b"");
        assert_eq!(decode("YWJjZ"), b"abc");
        assert_eq!(decode("-_-_"), [0xfb, 0xff, 0xbf]);
    }
}
