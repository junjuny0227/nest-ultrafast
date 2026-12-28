//! The JavaScript built-ins that translated code calls through one operation
//! (`Op::Builtin`, both backends): the frontend's registry (`frontend/lib/builtins.mjs`)
//! resolves a call by the declaration TypeScript gives its callee (`String.prototype.trim`,
//! `Math.max`, `encodeURIComponent`), and [`call`] runs it here, once for both backends.
//!
//! A prototype method runs on what the receiver IS at run time, as V8's property lookup
//! does: a `name: string` field of a JSON body can hold a number, and `any` receivers are
//! common. A string, number or boolean receiver gets this runtime's port of the method;
//! anything else (or a method not ported for that kind) fails as V8 would read it: a
//! `TypeError` for `null`/`undefined` and for a value without such a property, a refusal
//! (500 + log) where V8 would find a built-in method that is not reproduced here.
//!
//! Adding a built-in: a row in the frontend registry, its id in [`IDS`] and in
//! `nest_ultrafast_lir::BUILTINS`, and its arm here (or in the module it calls):
//! arrays in [`super::arrays`], `Object` and `JSON` in [`super::objects`].

use std::cell::Cell;
use std::hash::{BuildHasher, Hasher};

use super::collections::{self, Callbacks};
use super::number_format::{parse_float, to_fixed, to_precision, to_radix_string};
use super::string_methods::{self as strings, Search, Unit};
use super::{JsString, Prototype, TypeError, Value, date, number, uri};
use super::{arrays, objects};
use crate::exception::Thrown;

/// Every built-in [`call`] runs (`nest_ultrafast_lir::BUILTINS` lists the same).
pub const IDS: &[&str] = &[
    "String.prototype.at",
    "String.prototype.charAt",
    "String.prototype.charCodeAt",
    "String.prototype.codePointAt",
    "String.prototype.concat",
    "String.prototype.endsWith",
    "String.prototype.includes",
    "String.prototype.indexOf",
    "String.prototype.lastIndexOf",
    "String.prototype.padEnd",
    "String.prototype.padStart",
    "String.prototype.repeat",
    "String.prototype.replace",
    "String.prototype.replaceAll",
    "String.prototype.slice",
    "String.prototype.split",
    "String.prototype.startsWith",
    "String.prototype.substr",
    "String.prototype.substring",
    "String.prototype.toLowerCase",
    "String.prototype.toString",
    "String.prototype.toUpperCase",
    "String.prototype.trim",
    "String.prototype.trimEnd",
    "String.prototype.trimStart",
    "String.prototype.valueOf",
    "Number.prototype.toFixed",
    "Number.prototype.toPrecision",
    "Number.prototype.toString",
    "Number.prototype.valueOf",
    "Boolean.prototype.toString",
    "Boolean.prototype.valueOf",
    "Number.isFinite",
    "Number.isInteger",
    "Number.isNaN",
    "Number.isSafeInteger",
    "Number.parseFloat",
    "Math.abs",
    "Math.ceil",
    "Math.floor",
    "Math.max",
    "Math.min",
    "Math.random",
    "Math.round",
    "Math.sign",
    "Math.sqrt",
    "Math.trunc",
    "Array.isArray",
    "Array.from",
    "Array.prototype.at",
    "Array.prototype.concat",
    "Array.prototype.every",
    "Array.prototype.fill",
    "Array.prototype.findLast",
    "Array.prototype.findLastIndex",
    "Array.prototype.flat",
    "Array.prototype.flatMap",
    "Array.prototype.forEach",
    "Array.prototype.includes",
    "Array.prototype.indexOf",
    "Array.prototype.join",
    "Array.prototype.lastIndexOf",
    "Array.prototype.pop",
    "Array.prototype.reduce",
    "Array.prototype.reduceRight",
    "Array.prototype.reverse",
    "Array.prototype.shift",
    "Array.prototype.slice",
    "Array.prototype.sort",
    "Array.prototype.splice",
    "Array.prototype.toReversed",
    "Array.prototype.toSorted",
    "Array.prototype.unshift",
    "Object.entries",
    "Object.fromEntries",
    "Object.hasOwn",
    "Object.keys",
    "Object.values",
    "JSON.parse",
    "JSON.stringify",
    "new Map",
    "new Set",
    "Map.prototype.clear",
    "Map.prototype.delete",
    "Map.prototype.entries",
    "Map.prototype.forEach",
    "Map.prototype.get",
    "Map.prototype.has",
    "Map.prototype.keys",
    "Map.prototype.set",
    "Map.prototype.values",
    "Set.prototype.add",
    "Set.prototype.clear",
    "Set.prototype.delete",
    "Set.prototype.entries",
    "Set.prototype.forEach",
    "Set.prototype.has",
    "Set.prototype.keys",
    "Set.prototype.values",
    "Iterator.prototype.next",
    "new Date",
    "Date.UTC",
    "Date.parse",
    "Date.prototype.getDate",
    "Date.prototype.getDay",
    "Date.prototype.getFullYear",
    "Date.prototype.getHours",
    "Date.prototype.getMilliseconds",
    "Date.prototype.getMinutes",
    "Date.prototype.getMonth",
    "Date.prototype.getSeconds",
    "Date.prototype.getTime",
    "Date.prototype.getTimezoneOffset",
    "Date.prototype.getUTCDate",
    "Date.prototype.getUTCDay",
    "Date.prototype.getUTCFullYear",
    "Date.prototype.getUTCHours",
    "Date.prototype.getUTCMilliseconds",
    "Date.prototype.getUTCMinutes",
    "Date.prototype.getUTCMonth",
    "Date.prototype.getUTCSeconds",
    "Date.prototype.setDate",
    "Date.prototype.setFullYear",
    "Date.prototype.setHours",
    "Date.prototype.setMilliseconds",
    "Date.prototype.setMinutes",
    "Date.prototype.setMonth",
    "Date.prototype.setSeconds",
    "Date.prototype.setTime",
    "Date.prototype.setUTCDate",
    "Date.prototype.setUTCFullYear",
    "Date.prototype.setUTCHours",
    "Date.prototype.setUTCMilliseconds",
    "Date.prototype.setUTCMinutes",
    "Date.prototype.setUTCMonth",
    "Date.prototype.setUTCSeconds",
    "Date.prototype.toDateString",
    "Date.prototype.toISOString",
    "Date.prototype.toJSON",
    "Date.prototype.toString",
    "Date.prototype.toTimeString",
    "Date.prototype.toUTCString",
    "Date.prototype.valueOf",
    "Boolean",
    "class",
    "decodeURIComponent",
    "encodeURIComponent",
    "isFinite",
    "parseFloat",
    "crypto.createHash",
    "crypto.createHmac",
    "crypto.randomBytes",
    "crypto.timingSafeEqual",
    "Hash.prototype.update",
    "Hash.prototype.digest",
    "Hmac.prototype.update",
    "Hmac.prototype.digest",
    "Buffer.from",
    "Buffer.alloc",
    "Buffer.concat",
    "Buffer.byteLength",
    "Buffer.isBuffer",
    "Buffer.prototype.toString",
    "Buffer.prototype.toJSON",
    "Buffer.prototype.equals",
    "Buffer.prototype.subarray",
    "Buffer.prototype.slice",
    "Buffer.prototype.readUInt8",
    "Buffer.prototype.readUInt16LE",
    "Buffer.prototype.readUInt16BE",
    "Buffer.prototype.readUInt32LE",
    "Buffer.prototype.readUInt32BE",
    "Buffer.prototype.readUint8",
    "Buffer.prototype.readUint16LE",
    "Buffer.prototype.readUint16BE",
    "Buffer.prototype.readUint32LE",
    "Buffer.prototype.readUint32BE",
    "Buffer.prototype.readInt8",
    "Buffer.prototype.readInt16LE",
    "Buffer.prototype.readInt16BE",
    "Buffer.prototype.readInt32LE",
    "Buffer.prototype.readInt32BE",
    "fs.readFileSync",
    "module.path",
    "path.basename",
    "path.dirname",
    "path.extname",
    "path.isAbsolute",
    "path.join",
    "path.normalize",
    "path.relative",
    "path.resolve",
    "process.cwd",
    "new URL",
    "URL.canParse",
    "URL.prototype.toString",
    "URL.prototype.toJSON",
    "new URLSearchParams",
    "URLSearchParams.prototype.append",
    "URLSearchParams.prototype.delete",
    "URLSearchParams.prototype.get",
    "URLSearchParams.prototype.getAll",
    "URLSearchParams.prototype.has",
    "URLSearchParams.prototype.set",
    "URLSearchParams.prototype.toString",
    "Promise.allSettled",
    "Promise.race",
    "setTimeout",
    "setInterval",
    "clearTimeout",
    "clearInterval",
    "Timeout.prototype.close",
    "Timeout.prototype.hasRef",
    "Timeout.prototype.ref",
    "Timeout.prototype.refresh",
    "Timeout.prototype.unref",
];

/// Calls built-in `id` with `this` (a prototype method's receiver) and `args`. `callee`
/// is the call's source text (V8 puts it in `x is not a function`), `prototypes` the
/// built-in prototypes that have a property of the method's name (`Object` included).
pub fn call(
    id: &str,
    this: Option<&Value>,
    args: &[Value],
    callee: &str,
    prototypes: &[Prototype],
) -> Result<Value, Thrown> {
    call_with(id, this, args, callee, prototypes, None)
}

/// [`call`] with the function arguments of the call (`map.forEach(callback)`,
/// `Array.from(items, mapFn)`): `callbacks(i, args)` runs the `i`th, synchronously.
pub fn call_with(
    id: &str,
    this: Option<&Value>,
    args: &[Value],
    callee: &str,
    prototypes: &[Prototype],
    callbacks: Option<&mut Callbacks<'_>>,
) -> Result<Value, Thrown> {
    let mapped = callbacks.is_some();
    let mut none = |_: usize, _: Vec<Value>| -> Result<Value, Thrown> {
        Err(Thrown::unsupported(format!(
            "`{callee}` without the function argument it needs"
        )))
    };
    let callbacks: &mut Callbacks<'_> = match callbacks {
        Some(callbacks) => callbacks,
        None => &mut none,
    };
    match this {
        Some(this) => method(id, this, args, callee, prototypes, mapped, callbacks),
        None => match id {
            "Array.from" => collections::array_from(args, mapped, callbacks),
            "JSON.stringify" => objects::json_stringify(args, mapped.then_some(callbacks)),
            "JSON.parse" => objects::json_parse(args),
            _ => match id.strip_prefix("Object.") {
                Some(name) => objects::object_function(name, args),
                None => function(id, args),
            },
        },
    }
}

fn arg(args: &[Value], index: usize) -> Value {
    args.get(index).cloned().unwrap_or(Value::Undefined)
}

fn number_arg(args: &[Value], index: usize) -> Result<f64, TypeError> {
    arg(args, index).to_number()
}

fn method(
    id: &str,
    this: &Value,
    args: &[Value],
    callee: &str,
    prototypes: &[Prototype],
    mapped: bool,
    callbacks: &mut Callbacks<'_>,
) -> Result<Value, Thrown> {
    let name = id.rsplit('.').next().unwrap_or(id);
    if let Value::Object(object) = this
        && object.borrow().node().is_some()
    {
        return super::node::method(name, this, args, callee);
    }
    let ported = match this {
        Value::Array(items) => arrays::method(name, this, items, args, mapped, callbacks)?,
        Value::Object(_) if this.date_value().is_some() => date::method(name, this, args)?,
        Value::Object(object)
            if {
                let object = object.borrow();
                object.collection().is_some() || object.cursor().is_some()
            } =>
        {
            match collections::method(name, this, args, callbacks)? {
                Some(value) => Some(value),
                // Not ported: a name of its prototype is refused, any other is no
                // function (`size` included: a number).
                None => {
                    let object = object.borrow();
                    match collections::property(&object, &JsString::from(name)) {
                        Some(Err(refused)) => return Err(refused),
                        _ => return Err(TypeError(format!("{callee} is not a function")).into()),
                    }
                }
            }
        }
        Value::String(s) => string_method(name, s, args)?,
        Value::Number(n) => number_method(name, *n, args)?,
        Value::Bool(b) => match name {
            "toString" => Some(Value::str(if *b { "true" } else { "false" })),
            "valueOf" => Some(Value::Bool(*b)),
            _ => None,
        },
        _ => None,
    };
    if let Some(value) = ported {
        return Ok(value);
    }
    let (kind, what) = match this {
        Value::Undefined | Value::Null => {
            return Err(TypeError(format!(
                "Cannot read properties of {} (reading '{name}')",
                if matches!(this, Value::Null) {
                    "null"
                } else {
                    "undefined"
                }
            ))
            .into());
        }
        Value::String(_) => (Prototype::String, "String"),
        Value::Number(_) => (Prototype::Number, "Number"),
        Value::Bool(_) => (Prototype::Boolean, "Boolean"),
        Value::Array(_) => (Prototype::Array, "Array"),
        Value::Promise(_) => (Prototype::Promise, "Promise"),
        Value::Observable(_) => {
            return Err(Thrown::unsupported(format!(
                "calling `{name}()` of an Observable"
            )));
        }
        Value::Object(object) => {
            // A `Date` reaches here for a name `Date.prototype` lacks: as a plain object.
            let (own, plain, null_prototype) = {
                let object = object.borrow();
                (
                    object.get(&JsString::from(name)).is_some(),
                    object.is_plain() || object.date_value().is_some(),
                    object.has_null_prototype(),
                )
            };
            // An own property is a value, never a function, in what handlers build.
            if own || null_prototype {
                return Err(TypeError(format!("{callee} is not a function")).into());
            }
            if !plain {
                return Err(Thrown::unsupported(format!(
                    "calling `{name}()` of an instance of a class through a value of type `any`"
                )));
            }
            (Prototype::Object, "Object")
        }
    };
    if prototypes.contains(&kind) {
        // Logged as `nest-ultrafast does not support `Array.prototype.includes()` yet`.
        return Err(Thrown::unsupported(format!("`{what}.prototype.{name}()`")));
    }
    if prototypes.contains(&Prototype::Object) {
        return Err(Thrown::unsupported(format!("`Object.prototype.{name}()`")));
    }
    Err(TypeError(format!("{callee} is not a function")).into())
}

fn string_method(name: &str, s: &JsString, args: &[Value]) -> Result<Option<Value>, Thrown> {
    Ok(Some(match name {
        "at" => strings::unit(s, Unit::At, args)?,
        "charAt" => strings::unit(s, Unit::CharAt, args)?,
        "charCodeAt" => strings::unit(s, Unit::CharCodeAt, args)?,
        "codePointAt" => strings::unit(s, Unit::CodePointAt, args)?,
        "concat" => strings::concat(s, args)?,
        "endsWith" => strings::search(s, Search::EndsWith, args)?,
        "includes" => strings::search(s, Search::Includes, args)?,
        "indexOf" => strings::search(s, Search::IndexOf, args)?,
        "lastIndexOf" => strings::search(s, Search::LastIndexOf, args)?,
        "padEnd" => strings::pad(s, false, args)?,
        "padStart" => strings::pad(s, true, args)?,
        "repeat" => strings::repeat(s, args)?,
        "replace" => strings::replace(s, false, args)?,
        "replaceAll" => strings::replace(s, true, args)?,
        "slice" => strings::slice(s, args)?,
        "split" => strings::split(s, args)?,
        "startsWith" => strings::search(s, Search::StartsWith, args)?,
        "substr" => strings::substr(s, args)?,
        "substring" => strings::substring(s, args)?,
        "toLowerCase" => strings::change_case(s, false),
        "toUpperCase" => strings::change_case(s, true),
        "toString" | "valueOf" => Value::String(s.clone()),
        "trim" => strings::trim(s),
        "trimEnd" => strings::trim_end(s),
        "trimStart" => strings::trim_start_value(s),
        _ => return Ok(None),
    }))
}

/// The `RangeError`s and `URIError`s of these built-ins have V8's text exactly
/// (tests/builtins.rs compares them), so a caught one reads as in Node.
fn range_error(message: &str) -> Thrown {
    Thrown::exact_error(format!("RangeError: {message}"))
}

fn uri_error() -> Thrown {
    Thrown::exact_error("URIError: URI malformed")
}

fn number_method(name: &str, x: f64, args: &[Value]) -> Result<Option<Value>, Thrown> {
    let text = |s: String| Ok(Some(Value::String(JsString::from(s))));
    match name {
        "toString" => {
            let radix = match arg(args, 0) {
                Value::Undefined => 10.0,
                radix => strings::to_integer(&radix)?,
            };
            if !(2.0..=36.0).contains(&radix) {
                return Err(range_error(
                    "toString() radix argument must be between 2 and 36",
                ));
            }
            if radix == 10.0 || !x.is_finite() {
                return text(number::to_string(x));
            }
            text(to_radix_string(x, radix as u32))
        }
        "toFixed" => {
            let digits = strings::to_integer(&arg(args, 0))?;
            if !(0.0..=100.0).contains(&digits) {
                return Err(range_error(
                    "toFixed() digits argument must be between 0 and 100",
                ));
            }
            if !x.is_finite() {
                return text(number::to_string(x));
            }
            text(to_fixed(x, digits as u32))
        }
        "toPrecision" => {
            let precision = arg(args, 0);
            if matches!(precision, Value::Undefined) {
                return text(number::to_string(x));
            }
            let precision = strings::to_integer(&precision)?;
            if !x.is_finite() {
                return text(number::to_string(x));
            }
            if !(1.0..=100.0).contains(&precision) {
                return Err(range_error(
                    "toPrecision() argument must be between 1 and 100",
                ));
            }
            text(to_precision(x, precision as u32))
        }
        "valueOf" => Ok(Some(Value::Number(x))),
        _ => Ok(None),
    }
}

/// `Math.round`: V8 rounds .5 up (`Math.round(-2.5)` is `-2`) and keeps `-0`.
pub fn round(x: f64) -> f64 {
    if !x.is_finite() || x == 0.0 {
        return x;
    }
    let up = x.ceil();
    if up - 0.5 > x { up - 1.0 } else { up }
}

/// `Math.max` (`max: true`) and `Math.min`: every argument converted first, `NaN` wins,
/// `-0` is less than `+0`.
fn extremum(args: &[Value], max: bool) -> Result<Value, Thrown> {
    let mut numbers = Vec::with_capacity(args.len());
    for value in args {
        numbers.push(value.to_number()?);
    }
    let mut best = if max {
        f64::NEG_INFINITY
    } else {
        f64::INFINITY
    };
    for n in numbers {
        if n.is_nan() {
            return Ok(Value::Number(f64::NAN));
        }
        let better = if n == best && n == 0.0 {
            // +0 beats -0 for max, -0 beats +0 for min.
            n.is_sign_negative() != max
        } else if max {
            n > best
        } else {
            n < best
        };
        if better {
            best = n;
        }
    }
    Ok(Value::Number(best))
}

thread_local! {
    static RANDOM: Cell<(u64, u64)> = Cell::new({
        let seed = || std::collections::hash_map::RandomState::new().build_hasher().finish() | 1;
        (seed(), seed())
    });
}

/// `Math.random()`: xorshift128+ (as V8), seeded per thread from the process's random
/// hash keys. Any uniform double in `[0, 1)` is what JavaScript promises.
pub(crate) fn random() -> f64 {
    RANDOM.with(|state| {
        let (mut s1, s0) = state.get();
        s1 ^= s1 << 23;
        s1 ^= s1 >> 17;
        s1 ^= s0;
        s1 ^= s0 >> 26;
        state.set((s0, s1));
        (s0 >> 11) as f64 / (1u64 << 53) as f64
    })
}

fn is_integral(value: &Value) -> Option<f64> {
    match value {
        Value::Number(n) if n.is_finite() && n.trunc() == *n => Some(*n),
        _ => None,
    }
}

fn function(id: &str, args: &[Value]) -> Result<Value, Thrown> {
    let math =
        |f: fn(f64) -> f64| -> Result<Value, Thrown> { Ok(Value::Number(f(number_arg(args, 0)?))) };
    match id {
        "Number.isFinite" => Ok(Value::Bool(
            matches!(arg(args, 0), Value::Number(n) if n.is_finite()),
        )),
        "Number.isNaN" => Ok(Value::Bool(
            matches!(arg(args, 0), Value::Number(n) if n.is_nan()),
        )),
        "Number.isInteger" => Ok(Value::Bool(is_integral(&arg(args, 0)).is_some())),
        "Number.isSafeInteger" => Ok(Value::Bool(
            is_integral(&arg(args, 0)).is_some_and(|n| n.abs() <= 9_007_199_254_740_991.0),
        )),
        "isFinite" => Ok(Value::Bool(number_arg(args, 0)?.is_finite())),
        "Number.parseFloat" | "parseFloat" => {
            Ok(Value::Number(parse_float(&arg(args, 0).to_js_string()?)))
        }
        "Math.abs" => math(f64::abs),
        "Math.ceil" => math(f64::ceil),
        "Math.floor" => math(f64::floor),
        "Math.round" => math(round),
        "Math.sign" => math(|x| {
            if x.is_nan() || x == 0.0 {
                x
            } else {
                x.signum()
            }
        }),
        "Math.sqrt" => math(f64::sqrt),
        "Math.trunc" => math(f64::trunc),
        "Math.max" => extremum(args, true),
        "Math.min" => extremum(args, false),
        "Math.random" => Ok(Value::Number(random())),
        "Array.isArray" => Ok(Value::Bool(matches!(arg(args, 0), Value::Array(_)))),
        "new Date" => date::construct(args),
        "new Map" => collections::construct(false, args),
        "new Set" => collections::construct(true, args),
        "Date.UTC" => date::utc(args),
        "Date.parse" => Ok(Value::Number(date::parse_value(
            &arg(args, 0).to_js_string()?.to_string_lossy(),
        )?)),
        "Boolean" => Ok(Value::Bool(arg(args, 0).truthy())),
        // A class as a value: its name, and for one of the application how it is printed.
        "class" => {
            let printed = args.get(1).map(|text| match text {
                Value::String(text) => Some(text.to_string_lossy()),
                _ => None,
            });
            Ok(super::node::class_value(
                &arg(args, 0).to_js_string()?.to_string_lossy(),
                printed.as_ref().map(Option::as_deref),
            ))
        }
        "encodeURIComponent" => uri::encode_uri_component(&arg(args, 0).to_js_string()?)
            .map(Value::String)
            .ok_or_else(uri_error),
        "decodeURIComponent" => uri::decode_uri_component(&arg(args, 0).to_js_string()?)
            .map(Value::String)
            .ok_or_else(uri_error),
        "Promise.allSettled" => Ok(super::promise::promise_all_settled(&arg(args, 0))),
        "Promise.race" => Ok(super::promise::promise_race(&arg(args, 0))),
        "setTimeout" => super::timers::set(args, false),
        "setInterval" => super::timers::set(args, true),
        "clearTimeout" | "clearInterval" => super::timers::clear(&arg(args, 0)),
        _ => super::node::function(id, args)
            .unwrap_or_else(|| Err(Thrown::unsupported(format!("the built-in `{id}`")))),
    }
}
