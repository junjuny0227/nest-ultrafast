//! `@nestjs/passport` 12.0.2 on passport 0.7.0, with the strategies of passport-jwt 4.0.1
//! and passport-local 1.0.0.
//!
//! What the application's code reaches (the frontend writes it,
//! `frontend/lib/packages/passport.mjs`):
//!
//! - [`strategy`]: `super(options)` in the constructor of a class that extends
//!   `PassportStrategy(Strategy, name?)`. It checks the options as the strategy's own
//!   constructor does (passport-jwt's `TypeError`s), then registers the instance under its
//!   name once the container has it (`passport.use(name, this)`; the last one registered
//!   under a name wins), whose `validate` method passport calls by name.
//! - [`authenticate`]: what `AuthGuard(name).canActivate()` does through
//!   `passport.authenticate(name, options, callback)` with a custom callback: the
//!   strategy's `authenticate(req)` (the token's extraction and verification, or the
//!   credentials' lookup), `validate(...)`, then the callback's arguments
//!   `{ err, user, info, status }` (a promise), with `request.authInfo = info` set as the
//!   callback does. The guard's code (frontend) calls `handleRequest(err, user, info,
//!   context, status)` with them and sets `request.user`.
//!
//! An error a strategy passes to `fail()` (`new Error('No auth token')`, jsonwebtoken's
//! errors) and one `validate` threw are caught values here
//! ([`crate::exception::caught`]): `handleRequest` may throw them again or test them.
//! An error thrown out of a strategy's `authenticate()` (jsonwebtoken's `TypeError` for a
//! `null` payload, passport-local's `lookup()` on `null`) rejects the promise instead,
//! as `@nestjs/passport`'s `new Promise(...)` does: `handleRequest` is not called, and the
//! guard's `canActivate()` throws it (500 and Nest's `ExceptionsHandler` line).

use std::sync::{Arc, Mutex, PoisonError};

use crate::{
    Outcome,
    di::{self, Injected},
    exception::{self, Thrown},
    js::{self, JsString, Object, TypeError, Value, promise},
    packages::jwt,
    request,
};

/// A strategy passport knows by name.
struct Registered {
    name: String,
    instance: Injected,
    kind: Kind,
}

enum Kind {
    Jwt {
        extractors: Vec<Extractor>,
        secret: Value,
        verify_options: Value,
        pass_request: bool,
    },
    Local {
        username_field: JsString,
        password_field: JsString,
        pass_request: bool,
    },
}

/// One of passport-jwt's `ExtractJwt` extractors, as the frontend wrote it.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Extractor {
    /// `fromAuthHeaderWithScheme(scheme)` (lowercased) and
    /// `fromAuthHeaderAsBearerToken()` (`bearer`).
    Scheme(String),
    /// `fromHeader(name)`
    Header(String),
    /// `fromUrlQueryParameter(name)`
    Query(String),
    /// `fromBodyField(name)`
    Body(String),
}

/// The marker of the extractor list the frontend writes as `jwtFromRequest`.
pub const EXTRACTORS: &str = "\u{0}passport-jwt extractors";

static STRATEGIES: Mutex<Vec<Arc<Registered>>> = Mutex::new(Vec::new());

/// `passport.use(name, strategy)`: the last one registered under a name wins.
fn register(entry: Registered) {
    let mut strategies = STRATEGIES.lock().unwrap_or_else(PoisonError::into_inner);
    strategies.retain(|s| s.name != entry.name);
    strategies.push(Arc::new(entry));
}

fn registered(name: &str) -> Option<Arc<Registered>> {
    STRATEGIES
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .find(|s| s.name == name)
        .cloned()
}

/// `options.key` of the options object `super()` got (`undefined` reads as the callback
/// `PassportStrategy` appends, a function without such properties).
fn option(options: &Value, key: &str) -> Result<Value, Thrown> {
    match options {
        Value::Undefined => Ok(Value::Undefined),
        _ => js::get(options, key),
    }
}

/// `super(options)` of a strategy class: `[kind, name, options]` (`kind` is `jwt` or
/// `local`, `name` the second argument of `PassportStrategy()` or `undefined`).
///
/// The `TypeError`s it throws are passport-jwt's and passport-local's own texts.
pub fn strategy(args: Vec<Value>) -> Outcome {
    create_strategy(args).map_err(Thrown::exactly)
}

fn create_strategy(args: Vec<Value>) -> Outcome {
    let mut args = args.into_iter();
    let kind = string_of(args.next().unwrap_or(Value::Undefined));
    let name = args.next().unwrap_or(Value::Undefined);
    let options = args.next().unwrap_or(Value::Undefined);
    let (default_name, kind) = match kind.as_str() {
        "jwt" => ("jwt", jwt_strategy(&options)?),
        "local" => ("local", local_strategy(&options)?),
        other => {
            return Err(Thrown::unsupported(format!(
                "a passport strategy of kind `{other}`"
            )));
        }
    };
    // `passport.use(name, this)`, or `passport.use(this)` under `strategy.name`.
    let name = match name {
        Value::Undefined => default_name.to_owned(),
        Value::String(name) if !name.is_empty() => name.to_string_lossy(),
        _ => {
            return Err(Thrown::unsupported(
                "a strategy name that is not a non-empty string".to_owned(),
            ));
        }
    };
    let kind = Mutex::new(Some(kind));
    di::when_constructed(move |instance| {
        if let Some(kind) = kind.lock().unwrap_or_else(PoisonError::into_inner).take() {
            register(Registered {
                name,
                instance: instance.clone(),
                kind,
            });
        }
    });
    Ok(Value::Undefined)
}

/// passport-jwt's `JwtStrategy(options, verify)` constructor checks, in its order.
fn jwt_strategy(options: &Value) -> Result<Kind, Thrown> {
    if matches!(options, Value::Null) {
        return Err(TypeError(
            "Cannot read properties of null (reading 'secretOrKeyProvider')".to_owned(),
        )
        .into());
    }
    if option(options, "secretOrKeyProvider")?.truthy() {
        return Err(Thrown::unsupported(
            "`secretOrKeyProvider` of passport-jwt".to_owned(),
        ));
    }
    let secret = option(options, "secretOrKey")?;
    if !secret.truthy() {
        return Err(TypeError("JwtStrategy requires a secret or key".to_owned()).into());
    }
    let from_request = option(options, "jwtFromRequest")?;
    if !from_request.truthy() {
        return Err(TypeError(
            "JwtStrategy requires a function to retrieve jwt from requests (see option jwtFromRequest)"
                .to_owned(),
        )
        .into());
    }
    let extractors = match &from_request {
        Value::String(text) => parse_extractors(&text.to_string_lossy()),
        _ => None,
    }
    .ok_or_else(|| Thrown::unsupported("a `jwtFromRequest` the build did not write".to_owned()))?;
    let pass_request = option(options, "passReqToCallback")?.truthy();
    if option(options, "jsonWebTokenOptions")?.truthy() {
        return Err(Thrown::unsupported(
            "`jsonWebTokenOptions` of passport-jwt".to_owned(),
        ));
    }
    // `assign({}, jsonWebTokenOptions, { audience, issuer, algorithms, ignoreExpiration: !!x })`
    let mut verify_options = Object::new();
    for key in ["audience", "issuer", "algorithms"] {
        verify_options.set(JsString::from(key), option(options, key)?);
    }
    verify_options.set(
        JsString::from("ignoreExpiration"),
        Value::Bool(option(options, "ignoreExpiration")?.truthy()),
    );
    Ok(Kind::Jwt {
        extractors,
        secret,
        verify_options: Value::from_object(verify_options),
        pass_request,
    })
}

fn parse_extractors(text: &str) -> Option<Vec<Extractor>> {
    let rest = text.strip_prefix(EXTRACTORS)?;
    rest.split('\n')
        .skip(1)
        .map(|line| {
            let (kind, arg) = line.split_once(':')?;
            let arg = arg.to_owned();
            Some(match kind {
                "scheme" => Extractor::Scheme(arg),
                "header" => Extractor::Header(arg),
                "query" => Extractor::Query(arg),
                "body" => Extractor::Body(arg),
                _ => return None,
            })
        })
        .collect()
}

/// passport-local's `Strategy(options, verify)`.
fn local_strategy(options: &Value) -> Result<Kind, Thrown> {
    let field = |key: &str, default: &str| -> Result<JsString, Thrown> {
        let value = option(options, key)?;
        if !value.truthy() {
            return Ok(JsString::from(default));
        }
        match value {
            Value::String(text) => Ok(text),
            _ => Err(Thrown::unsupported(format!(
                "a passport-local `{key}` that is not a string"
            ))),
        }
    };
    if matches!(options, Value::Null) {
        return Err(TypeError(
            "Cannot read properties of null (reading 'usernameField')".to_owned(),
        )
        .into());
    }
    Ok(Kind::Local {
        username_field: field("usernameField", "username")?,
        password_field: field("passwordField", "password")?,
        pass_request: option(options, "passReqToCallback")?.truthy(),
    })
}

fn string_of(value: Value) -> String {
    match value {
        Value::String(text) => text.to_string_lossy(),
        _ => String::new(),
    }
}

/// The custom callback's arguments: `callback(err, user, info, status)`.
fn outcome(err: Value, user: Value, info: Value, status: Value) -> Value {
    Value::object(vec![
        ("err", err),
        ("user", user),
        ("info", info),
        ("status", status),
    ])
}

/// `passport.authenticate(name, { session: false }, callback)(request, response, next)`
/// of `AuthGuard(name)`: `[name, request]`; a promise of `{ err, user, info, status }`,
/// rejected with what `next(err)` gets (an unknown strategy).
pub fn authenticate(args: Vec<Value>) -> Outcome {
    let mut args = args.into_iter();
    let name = args.next().unwrap_or(Value::Undefined);
    let request = args.next().unwrap_or(Value::Undefined);
    let name = match name {
        Value::String(name) => name.to_string_lossy(),
        _ => {
            return Err(Thrown::unsupported(
                "`AuthGuard()` without a strategy name".to_owned(),
            ));
        }
    };
    Ok(promise::async_fn(async move {
        let Some(strategy) = registered(&name) else {
            // passport registers `session` itself (`SessionStrategy`), which is not
            // reproduced.
            if name == "session" {
                return Err(Thrown::unsupported(
                    "passport's `session` strategy".to_owned(),
                ));
            }
            return Err(Thrown::exact_error(format!(
                "Error: Unknown authentication strategy \"{name}\""
            )));
        };
        let result = match &strategy.kind {
            Kind::Jwt {
                extractors,
                secret,
                verify_options,
                pass_request,
            } => {
                let token = extract(extractors, &request)?;
                if !token.truthy() {
                    Attempt::Fail(no_auth_token(), Value::Undefined)
                } else {
                    // `jwt.verify(token, secretOrKey, options, (jwt_err, payload) => ...)`:
                    // what jsonwebtoken throws instead of passing it on escapes the
                    // strategy's `authenticate()`, so `@nestjs/passport`'s promise rejects
                    // with it and `handleRequest` is never called.
                    let verified = jwt::verify_callback(&token, secret, verify_options)
                        .map_err(Thrown::exactly)?;
                    match jwt::ported(verified) {
                        Err(thrown @ Thrown::Unsupported(_)) => return Err(thrown),
                        Err(thrown) => Attempt::Fail(exception::caught(thrown), Value::Undefined),
                        Ok(payload) => {
                            let args = if *pass_request {
                                vec![request.clone(), payload]
                            } else {
                                vec![payload]
                            };
                            validate(&strategy.instance, args).await?
                        }
                    }
                }
            }
            Kind::Local {
                username_field,
                password_field,
                pass_request,
            } => {
                let body = js::get(&request, "body")?;
                let query = request::request_query(&request)?;
                // A `TypeError` of `lookup()` (`null[key]` on an `a[b]` path) is thrown
                // outside passport-local's `try`: the promise rejects with it, as above.
                let mut username = lookup(&body, username_field).map_err(Thrown::exactly)?;
                if !username.truthy() {
                    username = lookup(&query, username_field).map_err(Thrown::exactly)?;
                }
                let mut password = lookup(&body, password_field).map_err(Thrown::exactly)?;
                if !password.truthy() {
                    password = lookup(&query, password_field).map_err(Thrown::exactly)?;
                }
                if !username.truthy() || !password.truthy() {
                    // `fail({ message: options.badRequestMessage || 'Missing credentials' }, 400)`
                    Attempt::Fail(
                        Value::object(vec![("message", Value::str("Missing credentials"))]),
                        Value::Number(400.0),
                    )
                } else {
                    let mut args = vec![username, password];
                    if *pass_request {
                        args.insert(0, request.clone());
                    }
                    validate(&strategy.instance, args).await?
                }
            }
        };
        let (err, user, info, status) = match result {
            Attempt::Error(err) => (err, Value::Undefined, Value::Undefined, Value::Undefined),
            Attempt::Fail(challenge, status) => {
                (Value::Null, Value::Bool(false), challenge, status)
            }
            Attempt::Success(user, info) => (Value::Null, user, info, Value::Undefined),
        };
        // The callback sets `request.authInfo = info` before it calls `handleRequest`.
        js::set(&request, "authInfo", info.clone())?;
        Ok(outcome(err, user, info, status))
    }))
}

/// How a strategy's `authenticate()` ended: `error(err)`, `fail(challenge, status)` or
/// `success(user, info)`.
enum Attempt {
    Error(Value),
    Fail(Value, Value),
    Success(Value, Value),
}

/// `new Error('No auth token')`, which passport-jwt passes to `fail()`.
fn no_auth_token() -> Value {
    exception::caught(Thrown::exact_error("Error: No auth token"))
}

/// `PassportStrategy`'s callback: `await this.validate(...params)`, then `done(null, user)`
/// (`done(null, ...array)`), or `done(err, null)` when it threw; the strategy's
/// `verified(err, user, info)` then calls `error`, `fail(info)` or `success(user, info)`.
async fn validate(instance: &Injected, args: Vec<Value>) -> Result<Attempt, Thrown> {
    let called = di::call(instance, "validate", "this.validate", args);
    let settled = match called {
        Ok(value) => promise::await_value(value).await,
        Err(thrown) => Err(thrown),
    };
    let result = match settled {
        Err(thrown @ Thrown::Unsupported(_)) => return Err(thrown),
        Err(thrown) => return Ok(Attempt::Error(exception::caught(thrown))),
        Ok(result) => result,
    };
    let (user, info) = match &result {
        Value::Array(items) => {
            let items = items.borrow();
            (
                items.first().cloned().unwrap_or(Value::Undefined),
                items.get(1).cloned().unwrap_or(Value::Undefined),
            )
        }
        _ => (result.clone(), Value::Undefined),
    };
    Ok(if user.truthy() {
        Attempt::Success(user, info)
    } else {
        Attempt::Fail(info, Value::Undefined)
    })
}

/// `jwtFromRequest(request)`: the first extractor's truthy token (`fromExtractors`).
fn extract(extractors: &[Extractor], request: &Value) -> Result<Value, Thrown> {
    let mut token = Value::Null;
    for extractor in extractors {
        if token.truthy() {
            break;
        }
        token = match extractor {
            Extractor::Scheme(scheme) => {
                let headers = js::get(request, "headers")?;
                let header = js::get(&headers, "authorization")?;
                match (&header, header.truthy()) {
                    (Value::String(text), true) => match parse_auth_header(&text.to_string_lossy())
                    {
                        Some((found, value)) if found.to_lowercase() == *scheme => {
                            Value::str(&value)
                        }
                        _ => Value::Null,
                    },
                    _ => Value::Null,
                }
            }
            Extractor::Header(name) => {
                let headers = js::get(request, "headers")?;
                let value = js::get(&headers, name)?;
                if value.truthy() { value } else { Value::Null }
            }
            Extractor::Query(name) => {
                let query = request::request_query(request)?;
                if query.has_own(&JsString::from(name.as_str())) {
                    js::get(&query, name)?
                } else {
                    Value::Null
                }
            }
            Extractor::Body(name) => {
                let body = js::get(request, "body")?;
                if body.truthy() && body.has_own(&JsString::from(name.as_str())) {
                    js::get(&body, name)?
                } else {
                    Value::Null
                }
            }
        };
    }
    Ok(token)
}

/// passport-jwt's `auth_header.parse()`: `/(\S+)\s+(\S+)/` (not anchored), JavaScript's
/// `\s` being its white space and line terminators.
fn parse_auth_header(text: &str) -> Option<(String, String)> {
    let units: Vec<char> = text.chars().collect();
    let non_space = |c: char| !is_js_space(c);
    // The leftmost match: the first run of non-space characters that some white space
    // and another non-space character follow (backtracking gives back characters of the
    // first group only when nothing else matches, which cannot help here).
    let mut start = 0;
    while start < units.len() {
        if !non_space(units[start]) {
            start += 1;
            continue;
        }
        let mut end = start;
        while end < units.len() && non_space(units[end]) {
            end += 1;
        }
        let mut value = end;
        while value < units.len() && is_js_space(units[value]) {
            value += 1;
        }
        if value > end && value < units.len() {
            let mut value_end = value;
            while value_end < units.len() && non_space(units[value_end]) {
                value_end += 1;
            }
            return Some((
                units[start..end].iter().collect(),
                units[value..value_end].iter().collect(),
            ));
        }
        // No white space or nothing after it: a later start cannot match either.
        return None;
    }
    None
}

/// JavaScript's `\s`: WhiteSpace and LineTerminator.
fn is_js_space(c: char) -> bool {
    matches!(
        c,
        '\u{9}' | '\u{a}' | '\u{b}' | '\u{c}' | '\u{d}' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200a}'
                | '\u{2028}'
                | '\u{2029}'
                | '\u{202f}'
                | '\u{205f}'
                | '\u{3000}'
                | '\u{feff}'
    )
}

/// passport-local's `lookup(obj, field)`: `a[b]` paths, a non-object value found, else
/// `null`.
fn lookup(object: &Value, field: &JsString) -> Result<Value, Thrown> {
    if !object.truthy() {
        return Ok(Value::Null);
    }
    let field = field.to_string_lossy();
    let joined: String = field.split(']').collect();
    let mut current = object.clone();
    for key in joined.split('[') {
        let prop = js::get(&current, key)?;
        match &prop {
            Value::Undefined => return Ok(Value::Null),
            Value::Null | Value::Array(_) | Value::Object(_) => current = prop,
            Value::Promise(_) | Value::Observable(_) => current = prop,
            _ => return Ok(prop),
        }
    }
    Ok(Value::Null)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auth_headers_split_as_the_regex_does() {
        let parse = |s: &str| parse_auth_header(s);
        assert_eq!(parse("Bearer abc"), Some(("Bearer".into(), "abc".into())));
        assert_eq!(
            parse("  Bearer \t abc def"),
            Some(("Bearer".into(), "abc".into()))
        );
        assert_eq!(parse("Bearer"), None);
        assert_eq!(parse("Bearer   "), None);
        assert_eq!(parse(""), None);
        assert_eq!(parse("a\u{a0}b"), Some(("a".into(), "b".into())));
    }

    #[test]
    fn extractor_lists_read_back() {
        let text = format!("{EXTRACTORS}\nscheme:bearer\nheader:x-token\nquery:t\nbody:f");
        assert_eq!(
            parse_extractors(&text),
            Some(vec![
                Extractor::Scheme("bearer".into()),
                Extractor::Header("x-token".into()),
                Extractor::Query("t".into()),
                Extractor::Body("f".into()),
            ])
        );
        assert_eq!(parse_extractors("scheme:bearer"), None);
    }
}
