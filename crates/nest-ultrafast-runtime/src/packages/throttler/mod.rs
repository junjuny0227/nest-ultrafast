//! `@nestjs/throttler` 6.6.0 to 6.8.x: `ThrottlerGuard` (by itself and as the base of an
//! application's class), the in-memory `ThrottlerStorageService` ([`storage`]),
//! `ThrottlerException` and the time helpers `seconds()` to `weeks()`.
//!
//! The guard's `canActivate` is code the frontend writes as methods of the guard class
//! (`frontend/lib/packages/throttler.mjs`), the way the package's own `canActivate` and
//! `handleRequest` call `this.shouldSkip()`, `this.getTracker()`, `this.generateKey()`
//! and `this.throwThrottlingException()`: an application's class that overrides them
//! gets its own called. That code reaches the package's logic through [`call`]
//! (`throttler.*`, `Op::Package`):
//!
//! - `list(options)`: the throttlers of `ThrottlerModule`'s options, sorted by `ttl`
//!   and named (`onModuleInit`);
//! - `resolve(options, throttler, metadata, release)`: one throttler for the route:
//!   skipped (`@SkipThrottle()`), or its `limit`, `ttl` and `blockDuration` (the
//!   route's or class's `@Throttle()` first, through `toNumber` from 6.7.1) and whether
//!   it sets headers;
//! - `tracker(options, req, release)`: the default `getTracker(req)`
//!   ([`ip::normalize`] from 6.7.0, `req.ip` as it is before);
//! - `key(className, handlerName, name, tracker)`: the default `generateKey()`
//!   (sha256 in hex);
//! - `retryAfter(req, throttler, hit)` and `headers(req, throttler, hit)`: the
//!   `Retry-After` and `X-RateLimit-*` headers on the response (they stay on the 429
//!   reply, as Express keeps headers set before an exception is answered);
//! - `detail(throttler, key, tracker, hit)`: `throwThrottlingException()`'s second
//!   argument;
//! - `errorMessage(options)`: the default `getErrorMessage()`;
//! - `exception(message)`: `new ThrottlerException(message)` (429), also for the
//!   application's `throw new ThrottlerException(...)`;
//! - `seconds(n)` ... `weeks(n)` (utilities.js).
//!
//! `release` is the installed version as `major * 10000 + minor * 100 + patch`: the
//! guard reproduces what changed within 6.x (`frontend/lib/versions.mjs` `FIXED_IN`,
//! `MODELLED_IN`). What the runtime does not reproduce is refused when a request meets
//! it (500 and the reason in the log): function values (`skipIf`, `getTracker` and
//! `generateKey` in the options, `Resolvable` values), `ignoreUserAgents` and an empty
//! throttler list.

pub mod ip;
pub mod storage;

use sha2::Digest;

use crate::{
    Outcome, Thrown, exception,
    js::{self, JsString, Object, Value, json, string_methods},
    request,
};

pub use storage::Storage;

/// The release that normalizes the default tracker (`MODELLED_IN.throttlerTracker`).
const TRACKER: f64 = 60700.0;
/// The release that reads the values through `toNumber` with `??` fallbacks
/// (`FIXED_IN.throttlerNumbers`).
const NUMBERS: f64 = 60701.0;
/// The release that also takes the IPv4 address out of a NAT64 one.
const NAT64: f64 = 60800.0;

/// `throttlerMessage` (throttler.exception.js).
const MESSAGE: &str = "ThrottlerException: Too Many Requests";

/// The metadata key prefixes of throttler.constants.js.
pub const LIMIT: &str = "THROTTLER:LIMIT";
pub const TTL: &str = "THROTTLER:TTL";
pub const BLOCK_DURATION: &str = "THROTTLER:BLOCK_DURATION";
pub const SKIP: &str = "THROTTLER:SKIP";

/// A function of the package that the guard's code calls (`throttler.<name>`).
pub fn call(function: &str, args: Vec<Value>) -> Outcome {
    let arg = |i: usize| args.get(i).cloned().unwrap_or(Value::Undefined);
    match function {
        "list" => list(&arg(0)),
        "resolve" => resolve(&arg(0), &arg(1), &arg(2), release(&arg(3))),
        "tracker" => tracker(&arg(0), &arg(1), release(&arg(2))),
        "key" => key(&arg(0), &arg(1), &arg(2), &arg(3)),
        "retryAfter" => retry_after(&arg(0), &arg(1), &arg(2)),
        "headers" => headers(&arg(0), &arg(1), &arg(2)),
        "detail" => detail(&arg(0), &arg(1), &arg(2), &arg(3)),
        "errorMessage" => error_message(&arg(0)),
        "exception" => Ok(exception::caught(throttler_exception(&arg(0))?)),
        "seconds" | "minutes" | "hours" | "days" | "weeks" => time(function, &arg(0)),
        other => Err(Thrown::unsupported(format!(
            "the package function `throttler.{other}`"
        ))),
    }
}

fn release(value: &Value) -> f64 {
    match value {
        Value::Number(n) => *n,
        _ => 0.0,
    }
}

fn get(object: &Value, key: &str) -> Result<Value, Thrown> {
    js::get(object, key)
}

fn is_array(value: &Value) -> bool {
    matches!(value, Value::Array(_))
}

/// `typeof value === 'function'`
fn is_function(value: &Value) -> bool {
    value.as_function().is_some()
}

/// `seconds(n)`, `minutes(n)`, `hours(n)`, `days(n)`, `weeks(n)` (utilities.js), with
/// JavaScript's `*` in the package's order.
fn time(function: &str, value: &Value) -> Outcome {
    let n = value.to_number()?;
    let seconds = |n: f64| n * 1000.0;
    let minutes = |n: f64| 60.0 * n * seconds(1.0);
    let hours = |n: f64| 60.0 * n * minutes(1.0);
    let days = |n: f64| 24.0 * n * hours(1.0);
    Ok(Value::Number(match function {
        "seconds" => seconds(n),
        "minutes" => minutes(n),
        "hours" => hours(n),
        "days" => days(n),
        _ => 7.0 * n * days(1.0),
    }))
}

/// A common option of the object form (`skipIf`, `ignoreUserAgents`, `getTracker`,
/// `generateKey`, `setHeaders`, `ipv6SubnetPrefix`); `undefined` for the array form.
fn common(options: &Value, key: &str) -> Result<Value, Thrown> {
    if is_array(options) {
        Ok(Value::Undefined)
    } else {
        get(options, key)
    }
}

/// `onModuleInit`'s `this.throttlers`: `(Array.isArray(options) ? options :
/// options.throttlers).sort(byTtl).map((opt) => ({ ...opt, name: opt.name ?? 'default' }))`.
fn list(options: &Value) -> Outcome {
    let throttlers = if is_array(options) {
        options.clone()
    } else if options.is_object() {
        get(options, "throttlers")?
    } else {
        return Err(Thrown::unsupported(
            "`ThrottlerModule` options that are neither an array nor an object".to_owned(),
        ));
    };
    let Value::Array(items) = &throttlers else {
        return Err(Thrown::unsupported(
            "`throttlers` of `ThrottlerModule`'s options that is not an array".to_owned(),
        ));
    };
    let items = items.borrow().clone();
    if items.is_empty() {
        return Err(Thrown::unsupported(
            "an empty throttler list (`ThrottlerGuard` warns about it and limits nothing)"
                .to_owned(),
        ));
    }
    // `first.ttl - second.ttl`: a consistent comparison only when every `ttl` is a number
    // (or converts to one), so that a stable sort by it is V8's order.
    let mut keyed = Vec::with_capacity(items.len());
    for item in items {
        if !matches!(item, Value::Object(_)) {
            return Err(Thrown::unsupported(
                "a throttler that is not an object".to_owned(),
            ));
        }
        let ttl = get(&item, "ttl")?;
        if is_function(&ttl) {
            return Err(Thrown::unsupported(
                "a `ttl` that is a function (`Resolvable`)".to_owned(),
            ));
        }
        keyed.push((ttl.to_number()?, item));
    }
    if keyed.len() > 1 && keyed.iter().any(|(ttl, _)| ttl.is_nan()) {
        return Err(Thrown::unsupported(
            "throttlers whose `ttl` is not a number, which `ThrottlerGuard` sorts in an order that depends on V8's sort"
                .to_owned(),
        ));
    }
    keyed.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    let mut named = Vec::with_capacity(keyed.len());
    for (_, item) in keyed {
        let mut object = Object::new();
        js::spread_into(&mut object, &item);
        let name = get(&item, "name")?;
        object.set(
            JsString::from("name"),
            if name.is_nullish() {
                Value::str("default")
            } else {
                name
            },
        );
        named.push(Value::from_object(object));
    }
    Ok(Value::array(named))
}

/// `key + name` of a metadata key, from the route's and class's metadata as the guard's
/// code read it (`reflector.getAllAndOverride(key, [handler, class])` each).
fn metadata(meta: &Value, prefix: &str, name: &JsString) -> Value {
    let mut key = JsString::from(prefix);
    key.push_js(name);
    match meta {
        Value::Object(object) => object
            .borrow()
            .get(&key)
            .cloned()
            .unwrap_or(Value::Undefined),
        _ => Value::Undefined,
    }
}

/// `toNumber(value, option, name)` (6.7.1)
fn to_number(value: &Value, option: &str, name: &JsString) -> Result<f64, Thrown> {
    let number = match value {
        Value::String(text) => match string_methods::trim(text) {
            Value::String(trimmed) if !trimmed.is_empty() => Value::Number(value.to_number()?),
            _ => value.clone(),
        },
        _ => value.clone(),
    };
    match number {
        Value::Number(n) if !n.is_nan() => Ok(n),
        _ => {
            let got = json::stringify(value)?
                .map_or_else(|| "undefined".to_owned(), |text| text.to_string_lossy());
            Err(Thrown::exact_error(format!(
                "Error: Invalid \"{option}\" for the \"{}\" throttler: expected a number, got {got}.",
                name.to_string_lossy()
            )))
        }
    }
}

fn refuse_function(value: &Value) -> Result<(), Thrown> {
    if is_function(value) {
        return Err(Thrown::unsupported(
            "a throttler value that is a function (`Resolvable`)".to_owned(),
        ));
    }
    Ok(())
}

/// One throttler for the route, as `canActivate` reads it before `handleRequest`:
/// `{ skip: true }`, or `{ skip: false, name, limit, ttl, blockDuration, setHeaders }`.
fn resolve(options: &Value, throttler: &Value, meta: &Value, release: f64) -> Outcome {
    let name = match get(throttler, "name")? {
        Value::String(name) => name,
        _ => {
            return Err(Thrown::unsupported(
                "a throttler `name` that is not a string".to_owned(),
            ));
        }
    };
    if metadata(meta, SKIP, &name).truthy() {
        return Ok(Value::object(vec![("skip", Value::Bool(true))]));
    }
    let skip_if = match get(throttler, "skipIf")? {
        found if found.truthy() => found,
        _ => common(options, "skipIf")?,
    };
    if skip_if.truthy() {
        return Err(Thrown::unsupported(
            "`skipIf` of `ThrottlerModule`'s options".to_owned(),
        ));
    }
    let routed = |prefix| metadata(meta, prefix, &name);
    let own = |key| get(throttler, key);
    let (limit, ttl, block_duration) = if release >= NUMBERS {
        let pick = |route: Value, module: Value| if route.is_nullish() { module } else { route };
        let limit = pick(routed(LIMIT), own("limit")?);
        refuse_function(&limit)?;
        let limit = to_number(&limit, "limit", &name)?;
        let ttl = pick(routed(TTL), own("ttl")?);
        refuse_function(&ttl)?;
        let ttl = to_number(&ttl, "ttl", &name)?;
        let block = match pick(routed(BLOCK_DURATION), own("blockDuration")?) {
            found if found.is_nullish() => Value::Number(ttl),
            found => found,
        };
        refuse_function(&block)?;
        let block = to_number(&block, "blockDuration", &name)?;
        (limit, ttl, block)
    } else {
        // `routeOrClassLimit || namedThrottler.limit` and the values as they are: the
        // same as later releases for positive numbers, which is all that is reproduced.
        let pick = |route: Value, module: Value| if route.truthy() { route } else { module };
        let limit = pick(routed(LIMIT), own("limit")?);
        let ttl = pick(routed(TTL), own("ttl")?);
        let block = pick(
            pick(routed(BLOCK_DURATION), own("blockDuration")?),
            ttl.clone(),
        );
        let positive = |value: &Value| match value {
            Value::Number(n) if *n > 0.0 => Ok(*n),
            _ => Err(Thrown::unsupported(format!(
                "a throttler `limit`, `ttl` or `blockDuration` that is not a positive number with @nestjs/throttler {}, before 6.7.1 (which converts strings and counts `0`)",
                version(release)
            ))),
        };
        (positive(&limit)?, positive(&ttl)?, positive(&block)?)
    };
    for key in ["getTracker", "generateKey"] {
        if !own(key)?.is_nullish() || !common(options, key)?.is_nullish() {
            return Err(Thrown::unsupported(format!(
                "`{key}` in `ThrottlerModule`'s options"
            )));
        }
    }
    let user_agents = match own("ignoreUserAgents")? {
        found if !found.is_nullish() => found,
        _ => common(options, "ignoreUserAgents")?,
    };
    if is_array(&user_agents) {
        return Err(Thrown::unsupported(
            "`ignoreUserAgents` of `ThrottlerModule`'s options".to_owned(),
        ));
    }
    let set_headers = match own("setHeaders")? {
        found if !found.is_nullish() => found,
        _ => match common(options, "setHeaders")? {
            found if !found.is_nullish() => found,
            _ => Value::Bool(true),
        },
    };
    Ok(Value::object(vec![
        ("skip", Value::Bool(false)),
        ("name", Value::String(name)),
        ("limit", Value::Number(limit)),
        ("ttl", Value::Number(ttl)),
        ("blockDuration", Value::Number(block_duration)),
        ("setHeaders", Value::Bool(set_headers.truthy())),
    ]))
}

fn version(release: f64) -> String {
    let release = release as u32;
    format!(
        "{}.{}.{}",
        release / 10000,
        release / 100 % 100,
        release % 100
    )
}

/// The default `getTracker(req)`: `normalizeIp(req.ip, this.ipv6SubnetPrefix)` (6.7.0),
/// `req.ip` before.
fn tracker(options: &Value, req: &Value, release: f64) -> Outcome {
    let ip = get(req, "ip")?;
    if release < TRACKER {
        return Ok(ip);
    }
    let Value::String(text) = &ip else {
        return Ok(ip);
    };
    // `onModuleInit`: `this.options.ipv6SubnetPrefix ?? 64` for the object form.
    let prefix = match common(options, "ipv6SubnetPrefix")? {
        Value::Number(n) => Some(n),
        Value::Undefined | Value::Null => None,
        // `Number.isFinite()` of anything else is false: the default.
        _ => Some(f64::NAN),
    };
    if text.units().iter().any(|&u| u >= 0x80) {
        // Not an address (`net.isIP()` matches ASCII only), and no `%` zone in it that
        // the package would cut off before the ASCII part: refused rather than guessed.
        return if text.units().contains(&u16::from(b'%')) {
            Err(Thrown::unsupported(
                "a non-ASCII `req.ip` with a zone".to_owned(),
            ))
        } else {
            Ok(ip)
        };
    }
    Ok(Value::str(&ip::normalize(
        &text.to_string_lossy(),
        prefix,
        release >= NAT64,
    )))
}

/// The default `generateKey(context, suffix, name)`:
/// `sha256(`${context.getClass().name}-${context.getHandler().name}-${name}-${suffix}`)`.
fn key(class: &Value, handler: &Value, name: &Value, tracker: &Value) -> Outcome {
    let mut text = JsString::new();
    for (i, part) in [class, handler, name, tracker].into_iter().enumerate() {
        if i > 0 {
            text.push_str("-");
        }
        text.push_js(&part.to_js_string()?);
    }
    // `crypto.createHash('sha256').update(text)`: the string as UTF-8.
    let digest = sha2::Sha256::digest(text.to_utf8());
    Ok(Value::str(
        &digest
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>(),
    ))
}

/// `name === 'default' ? '' : `-${name}``
fn suffix(name: &Value) -> Result<String, Thrown> {
    Ok(match name {
        Value::String(name) if name.eq_str("default") => String::new(),
        other => format!("-{}", other.to_js_string()?.to_string_lossy()),
    })
}

/// `res.header(name, value)` (Express's `res.set`: `String(value)`) on the route's
/// response.
fn set_header(req: &Value, name: &str, value: &Value) -> Result<(), Thrown> {
    let request = request::of_object(req).ok_or_else(|| {
        Thrown::unsupported(
            "`ThrottlerGuard` around a gateway's message (`@SkipThrottle()` there does not name this throttler), or for a request object that is not the route's"
                .to_owned(),
        )
    })?;
    request.set_response_header(name, &value.to_js_string()?.to_string_lossy());
    Ok(())
}

/// `Retry-After[-name]` of a blocked request (with `setHeaders`).
fn retry_after(req: &Value, throttler: &Value, hit: &Value) -> Outcome {
    if get(throttler, "setHeaders")?.truthy() {
        let name = format!("Retry-After{}", suffix(&get(throttler, "name")?)?);
        set_header(req, &name, &get(hit, "timeToBlockExpire")?)?;
    }
    Ok(Value::Undefined)
}

/// `X-RateLimit-Limit`, `-Remaining` (`Math.max(0, limit - totalHits)`) and `-Reset`
/// (with `setHeaders`).
fn headers(req: &Value, throttler: &Value, hit: &Value) -> Outcome {
    if !get(throttler, "setHeaders")?.truthy() {
        return Ok(Value::Undefined);
    }
    let suffix = suffix(&get(throttler, "name")?)?;
    let limit = get(throttler, "limit")?.to_number()?;
    let total = get(hit, "totalHits")?.to_number()?;
    let difference = limit - total;
    // `Math.max(0, x)`: NaN stays NaN, -0 is 0.
    let remaining = if difference.is_nan() {
        f64::NAN
    } else if difference > 0.0 {
        difference
    } else {
        0.0
    };
    set_header(
        req,
        &format!("X-RateLimit-Limit{suffix}"),
        &Value::Number(limit),
    )?;
    set_header(
        req,
        &format!("X-RateLimit-Remaining{suffix}"),
        &Value::Number(remaining),
    )?;
    set_header(
        req,
        &format!("X-RateLimit-Reset{suffix}"),
        &get(hit, "timeToExpire")?,
    )?;
    Ok(Value::Undefined)
}

/// `{ limit, ttl, key, tracker, totalHits, timeToExpire, isBlocked, timeToBlockExpire }`
fn detail(throttler: &Value, key: &Value, tracker: &Value, hit: &Value) -> Outcome {
    Ok(Value::object(vec![
        ("limit", get(throttler, "limit")?),
        ("ttl", get(throttler, "ttl")?),
        ("key", key.clone()),
        ("tracker", tracker.clone()),
        ("totalHits", get(hit, "totalHits")?),
        ("timeToExpire", get(hit, "timeToExpire")?),
        ("isBlocked", get(hit, "isBlocked")?),
        ("timeToBlockExpire", get(hit, "timeToBlockExpire")?),
    ]))
}

/// The default `getErrorMessage()`: the object form's `errorMessage` when it is set
/// (not a function here), else `throttlerMessage`.
fn error_message(options: &Value) -> Outcome {
    if is_array(options) {
        return Ok(Value::str(MESSAGE));
    }
    let message = get(options, "errorMessage")?;
    if !message.truthy() {
        return Ok(Value::str(MESSAGE));
    }
    if is_function(&message) {
        return Err(Thrown::unsupported(
            "an `errorMessage` function in `ThrottlerModule`'s options".to_owned(),
        ));
    }
    Ok(message)
}

/// `new ThrottlerException(message)`: `super(`${message || throttlerMessage}`, 429)`.
fn throttler_exception(message: &Value) -> Result<Thrown, Thrown> {
    let text = if message.truthy() {
        message.to_js_string()?.to_string_lossy()
    } else {
        MESSAGE.to_owned()
    };
    Ok(Thrown::package_http("ThrottlerException", &text, 429))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn time_helpers_multiply_as_the_package_does() {
        let at = |f, n| call(f, vec![Value::Number(n)]).unwrap();
        assert!(at("seconds", 1.5).strict_equals(&Value::Number(1500.0)));
        assert!(at("minutes", 2.0).strict_equals(&Value::Number(120_000.0)));
        assert!(at("hours", 1.0).strict_equals(&Value::Number(3_600_000.0)));
        assert!(at("days", 1.0).strict_equals(&Value::Number(86_400_000.0)));
        assert!(at("weeks", 1.0).strict_equals(&Value::Number(604_800_000.0)));
    }

    #[test]
    fn the_default_key_is_the_sha256_of_the_route_and_tracker() {
        // `require('node:crypto').createHash('sha256').update('C-h-default-1.2.3.4').digest('hex')`
        let key = key(
            &Value::str("C"),
            &Value::str("h"),
            &Value::str("default"),
            &Value::str("1.2.3.4"),
        )
        .unwrap();
        assert!(key.strict_equals(&Value::str(
            "7423e4361cd91234e1d53b4288fc715565102ee205cc344eac3a499e2a8baf18"
        )));
    }

    #[test]
    fn values_go_through_to_number_from_6_7_1() {
        let throttler = Value::object(vec![
            ("name", Value::str("default")),
            ("limit", Value::str(" 3 ")),
            ("ttl", Value::Number(1000.0)),
        ]);
        let meta = Value::from_object(Object::new());
        let options = Value::array(vec![]);
        let resolved = resolve(&options, &throttler, &meta, 60800.0).unwrap();
        assert!(
            get(&resolved, "limit")
                .unwrap()
                .strict_equals(&Value::Number(3.0))
        );
        assert!(
            get(&resolved, "blockDuration")
                .unwrap()
                .strict_equals(&Value::Number(1000.0))
        );
        let bad = Value::object(vec![("name", Value::str("x")), ("ttl", Value::Number(1.0))]);
        match resolve(&options, &bad, &meta, 60800.0) {
            Err(Thrown::Error(error)) => assert_eq!(
                error.text(),
                "Error: Invalid \"limit\" for the \"x\" throttler: expected a number, got undefined."
            ),
            other => panic!("{other:?}"),
        }
        // Before 6.7.1 a string is refused, not converted.
        assert!(matches!(
            resolve(&options, &throttler, &meta, 60600.0),
            Err(Thrown::Unsupported(_))
        ));
    }
}
