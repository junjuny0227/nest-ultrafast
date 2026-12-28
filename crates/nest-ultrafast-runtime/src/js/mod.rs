//! JavaScript values with JavaScript's own semantics, for translated handler code.
//!
//! Handler bodies are compiled to Rust over [`Value`]. Everything a handler can observe
//! or send goes through these rules, written to match V8 (Node.js) exactly:
//!
//! - strings are UTF-16 code units ([`JsString`]), so `length`, lone surrogates and
//!   `JSON.stringify` escaping behave as in JavaScript;
//! - numbers print with `Number.prototype.toString` ([`number`]);
//! - objects keep JavaScript's property order (integer-like keys first, ascending, then
//!   insertion order) and remember whether they have a prototype, because
//!   `String(Object.create(null))` throws;
//! - `JSON.parse` reports V8's exact error messages ([`json`]).
//!
//! `tests/js_semantics.rs` checks these against a real Node.js process.

pub mod arrays;
pub mod buffer;
pub mod builtins;
mod case_table;
pub mod class;
pub mod collections;
pub mod crypto;
pub mod date;
pub mod function;
pub mod inspect;
pub mod json;
pub mod node;
pub mod number;
pub mod number_format;
pub mod objects;
pub mod path;
pub mod promise;
pub mod rx;
mod string;
pub mod string_methods;
pub mod syntax;
pub mod timers;
pub mod uri;
pub mod url;
mod value;

pub use class::{Class, Getter, Transform};
pub use crypto::random_uuid;
pub use function::Function;
pub use inspect::{console_error, console_log};
pub(crate) use promise::next_tick;
pub use promise::{async_fn, await_value, promise_all, promise_resolve, run_microtasks};
pub use string::JsString;
pub use value::{Object, Shared, TypeError, Value};

use crate::exception::Thrown;

/// `a + b`
pub fn add(a: &Value, b: &Value) -> Result<Value, TypeError> {
    let a = a.to_primitive()?;
    let b = b.to_primitive()?;
    if matches!(a, Value::String(_)) || matches!(b, Value::String(_)) {
        let mut out = a.to_js_string()?;
        out.push_js(&b.to_js_string()?);
        Ok(Value::String(out))
    } else {
        Ok(Value::Number(a.to_number()? + b.to_number()?))
    }
}

/// `a === b`
pub fn strict_equals(a: &Value, b: &Value) -> bool {
    a.strict_equals(b)
}

/// `-a`
pub fn negate(a: &Value) -> Result<Value, TypeError> {
    Ok(Value::Number(-a.to_number()?))
}

/// `+a`, `Number(a)`
pub fn to_number(a: &Value) -> Result<Value, TypeError> {
    Ok(Value::Number(a.to_number()?))
}

/// `String(a)`
pub fn string(a: &Value) -> Result<Value, TypeError> {
    Ok(Value::String(a.to_js_string()?))
}

/// `` `quasi0${a}quasi1${b}quasi2` ``: `quasis` has one more element than `values`.
pub fn template(quasis: &[&str], values: &[Value]) -> Result<Value, TypeError> {
    let mut out = JsString::from(quasis[0]);
    for (value, quasi) in values.iter().zip(&quasis[1..]) {
        out.push_js(&value.to_js_string()?);
        out.push_str(quasi);
    }
    Ok(Value::String(out))
}

/// `object.key` or `object['key']`: an own property, else a getter of the object's
/// entity class (called with the object as `this`).
pub fn get(object: &Value, key: &str) -> Result<Value, Thrown> {
    let key = JsString::from(key);
    if let Value::Object(target) = object {
        let getter = {
            let target = target.borrow();
            match target.get(&key) {
                Some(value) => return Ok(value.clone()),
                None => {
                    if let Some(read) = collections::property(&target, &key) {
                        return read;
                    }
                    target
                        .class()
                        .and_then(|class| class.getter(&key.to_string_lossy()))
                }
            }
        };
        return match getter {
            Some(getter) => crate::stack::room(|| {
                crate::stack::check()?;
                getter(object)
            }),
            None => match target.borrow().behind_a_reference() {
                Some(what) => Err(Thrown::unsupported(format!("reading `{key}` of {what}"))),
                None => Ok(Value::Undefined),
            },
        };
    }
    Ok(object.get(&key)?)
}

/// A built-in prototype other than `Object.prototype`, for [`get_checked`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Prototype {
    String,
    Array,
    Number,
    Boolean,
    Promise,
    /// `Object.prototype`: only built-in calls name it ([`builtins::call`]).
    Object,
}

/// `object.key` where `key` is also the name of a property of the built-in
/// `prototypes` (`payload.sub`: `String.prototype.sub`), and not of `Object.prototype`.
/// A plain object (a parsed JSON payload) answers its own property or `undefined`, as
/// V8 does; a value whose prototype chain has `key` (a string for `sub`) would answer
/// the built-in function, which is refused (500 + log) instead of read as something
/// else. Instances of classes are refused unless the property is their own or a getter
/// of their entity class.
/// `array[index]`, `index` a number: as V8, the element at the property key
/// `ToString(index)` (`-0` is `"0"`), or `undefined` for a key that is no index of the
/// array (no numeric key is a property of `Array.prototype`). A value that is not an array
/// (the type checker said it was) is refused.
pub fn get_index(object: &Value, index: &Value) -> Result<Value, Thrown> {
    let Value::Number(n) = index else {
        return Err(Thrown::unsupported(
            "`array[index]` with an index that is not a number".to_owned(),
        ));
    };
    match object {
        Value::Undefined | Value::Null => {
            let key = index.to_js_string()?;
            get(object, &key.to_string_lossy())
        }
        Value::Array(items) => {
            let items = items.borrow();
            Ok(
                if *n >= 0.0 && n.fract() == 0.0 && *n < items.len() as f64 {
                    items[*n as usize].clone()
                } else {
                    Value::Undefined
                },
            )
        }
        _ => Err(Thrown::unsupported(
            "`value[index]` of a value that is not an array".to_owned(),
        )),
    }
}

/// `array[index] = value` where the TypeScript types say `array` is an array and
/// `index` a number: the property `ToString(index)` (an element for an array index,
/// [`set`]'s refusal for a hole, a negative or a fractional index).
pub fn set_index(object: &Value, index: &Value, value: Value) -> Result<(), Thrown> {
    if !matches!(index, Value::Number(_)) {
        return Err(Thrown::unsupported(
            "`array[index] = value` with an index that is not a number".to_owned(),
        ));
    }
    let key = index.to_js_string()?;
    set(object, &key.to_string_lossy(), value)
}

pub fn get_checked(object: &Value, key: &str, prototypes: &[Prototype]) -> Result<Value, Thrown> {
    let refuse = |what: &str| {
        Err(Thrown::unsupported(format!(
            "reading `{key}` of {what}, whose prototype has a `{key}` (V8 answers the inherited function)"
        )))
    };
    let prototype = match object {
        Value::Undefined | Value::Null => return get(object, key),
        Value::Object(target) => {
            let (own, plain, getter) = {
                let target = target.borrow();
                let own = target.get(&JsString::from(key)).is_some();
                let getter = target.class().and_then(|class| class.getter(key)).is_some()
                    || target.node().is_some()
                    || target.function().is_some()
                    || target.request().is_some();
                (own, target.is_plain(), getter)
            };
            if own || plain || getter {
                return get(object, key);
            }
            return refuse("an instance of a class");
        }
        Value::String(_) => Prototype::String,
        Value::Array(_) => Prototype::Array,
        Value::Number(_) => Prototype::Number,
        Value::Bool(_) => Prototype::Boolean,
        Value::Promise(_) => Prototype::Promise,
        Value::Observable(_) => return refuse("an Observable"),
    };
    if prototypes.contains(&prototype) {
        let what = match prototype {
            Prototype::String => "a string",
            Prototype::Array => "an array",
            Prototype::Number => "a number",
            Prototype::Boolean => "a boolean",
            Prototype::Promise => "a promise",
            Prototype::Object => "an object",
        };
        return refuse(what);
    }
    get(object, key)
}

/// A class field defined on a new instance (`useDefineForClassFields`): an own
/// property, whatever the class's getters are.
pub fn define_field(object: &Value, key: &str, value: Value) {
    if let Value::Object(target) = object {
        target.borrow().set(JsString::from(key), value);
    }
}

/// The `TypeError` of assigning a property that the object's class defines with a
/// getter only, as strict-mode code does.
fn getter_only(target: &Object, key: &JsString) -> Option<TypeError> {
    let class = target.class()?;
    (target.get(key).is_none() && class.getter(&key.to_string_lossy()).is_some()).then(|| {
        TypeError(format!(
            "Cannot set property {key} of #<{}> which has only a getter",
            class.name
        ))
    })
}

/// `Object.assign(target, ...sources)`: the own enumerable properties of each source
/// assigned to `target` in order (`[[Set]]`, which throws on a getter-only property),
/// then `target`.
pub fn object_assign(target: &Value, sources: &[Value]) -> Result<Value, Thrown> {
    let Value::Object(object) = target else {
        return Err(match target {
            Value::Undefined | Value::Null => {
                TypeError("Cannot convert undefined or null to object".to_owned()).into()
            }
            _ => Thrown::unsupported("`Object.assign()` on a primitive or an array".to_owned()),
        });
    };
    for source in sources {
        let mut copied = Object::new();
        spread_into(&mut copied, source);
        let mut object = object.borrow();
        if let Some(fastify) = copied.request() {
            object.make_request(fastify);
        }
        for (key, value) in copied.entries() {
            crate::request::assign(target, &mut object, key, value)?;
            if let Some(function) = object.function() {
                function.writable(key)?;
            }
            if let Some(error) = getter_only(&object, key) {
                return Err(error.into());
            }
            object.set(key.clone(), value.clone());
        }
    }
    Ok(target.clone())
}

/// `JSON.stringify(value)`: a string, or `undefined` for values JSON cannot represent.
/// A value that contains itself throws.
pub fn json_stringify(value: &Value) -> Result<Value, TypeError> {
    if function::is_function(value) {
        return Ok(Value::Undefined);
    }
    Ok(json::stringify(value)?.map_or(Value::Undefined, Value::String))
}

/// `a - b`
pub fn subtract(a: &Value, b: &Value) -> Result<Value, TypeError> {
    Ok(Value::Number(a.to_number()? - b.to_number()?))
}

/// `a * b`
pub fn multiply(a: &Value, b: &Value) -> Result<Value, TypeError> {
    Ok(Value::Number(a.to_number()? * b.to_number()?))
}

/// `a / b`
pub fn divide(a: &Value, b: &Value) -> Result<Value, TypeError> {
    Ok(Value::Number(a.to_number()? / b.to_number()?))
}

/// `a % b`: the remainder takes the sign of the dividend, like C's `fmod` (and Rust's `%`).
pub fn remainder(a: &Value, b: &Value) -> Result<Value, TypeError> {
    Ok(Value::Number(a.to_number()? % b.to_number()?))
}

/// `IsLessThan(a, b)`: `None` when either side is `NaN` (every comparison is false).
/// Two strings compare by UTF-16 code units; anything else as numbers.
fn less_than(a: &Value, b: &Value) -> Result<Option<bool>, TypeError> {
    let a = a.to_primitive_number()?;
    let b = b.to_primitive_number()?;
    if let (Value::String(a), Value::String(b)) = (&a, &b) {
        return Ok(Some(a.units() < b.units()));
    }
    let (a, b) = (a.to_number()?, b.to_number()?);
    Ok(if a.is_nan() || b.is_nan() {
        None
    } else {
        Some(a < b)
    })
}

/// `a < b`
pub fn lt(a: &Value, b: &Value) -> Result<Value, TypeError> {
    Ok(Value::Bool(less_than(a, b)? == Some(true)))
}

/// `a > b`
pub fn gt(a: &Value, b: &Value) -> Result<Value, TypeError> {
    let a = a.to_primitive_number()?;
    Ok(Value::Bool(less_than(b, &a)? == Some(true)))
}

/// `a <= b`
pub fn le(a: &Value, b: &Value) -> Result<Value, TypeError> {
    let a = a.to_primitive_number()?;
    Ok(Value::Bool(less_than(b, &a)? == Some(false)))
}

/// `a >= b`
pub fn ge(a: &Value, b: &Value) -> Result<Value, TypeError> {
    Ok(Value::Bool(less_than(a, b)? == Some(false)))
}

/// `x++` and `x--` (and the prefix forms): the old value as a number, and the new one.
pub fn update(value: &Value, delta: f64) -> Result<(Value, Value), TypeError> {
    let old = value.to_number()?;
    Ok((Value::Number(old), Value::Number(old + delta)))
}

/// `object.key = value`, as strict-mode code does it (TypeScript emits `"use strict"`).
pub fn set(object: &Value, key: &str, value: Value) -> Result<(), Thrown> {
    let key = JsString::from(key);
    match object {
        Value::Undefined | Value::Null => Err(TypeError(format!(
            "Cannot set properties of {} (setting '{key}')",
            if matches!(object, Value::Null) {
                "null"
            } else {
                "undefined"
            }
        ))
        .into()),
        Value::Object(target) => {
            let mut target = target.borrow();
            if let Some(error) = getter_only(&target, &key) {
                return Err(error.into());
            }
            crate::request::assign(object, &mut target, &key, &value)?;
            if let Some(function) = target.function() {
                function.writable(&key)?;
            }
            if let Some(node::NodeObject::Opaque(opaque)) = target.node()
                && let Some(assign) = opaque.assign
                && assign(opaque, &key.to_string_lossy(), &value)
            {
                return Ok(());
            }
            // `client.userId = id`: free, unless the object has a property of that name.
            let free = matches!(
                target.node(),
                Some(node::NodeObject::Opaque(opaque))
                    if opaque.members.is_some_and(|members| {
                        members(opaque, &key.to_string_lossy()).is_none()
                    })
            );
            if !free && (target.node().is_some() || target.thrown().is_some()) {
                return Err(Thrown::unsupported(format!(
                    "setting `{key}` on a built-in object of Node (a `Buffer`, `URL`, ...) or a caught error"
                )));
            }
            if let Some(what) = target.behind_a_reference() {
                return Err(Thrown::unsupported(format!("setting `{key}` of {what}")));
            }
            target.set(key, value);
            Ok(())
        }
        Value::Array(items) => {
            let mut items = items.borrow();
            match key.array_index().map(|index| index as usize) {
                Some(index) if index < items.len() => items[index] = value,
                Some(index) if index == items.len() => items.push(value),
                _ => {
                    return Err(Thrown::unsupported(format!(
                        "setting `{key}` on an array (holes, `length` and named array properties)"
                    )));
                }
            }
            Ok(())
        }
        primitive => {
            let kind = match primitive {
                Value::String(_) => "string",
                Value::Number(_) => "number",
                _ => "boolean",
            };
            Err(TypeError(format!(
                "Cannot create property '{key}' on {kind} '{}'",
                primitive.to_js_string()?
            ))
            .into())
        }
    }
}

/// An object literal's `key: value`.
pub fn put(target: &mut Object, key: &str, value: Value) {
    target.set(JsString::from(key), value);
}

/// An object literal's `...source`: the own enumerable properties of `source`
/// (`CopyDataProperties`). `null`, `undefined`, numbers and booleans have none.
pub fn spread_into(target: &mut Object, source: &Value) {
    if let Some(bytes) = node::bytes_of(source) {
        for (index, byte) in bytes.into_iter().enumerate() {
            target.set(
                JsString::from(index.to_string().as_str()),
                Value::Number(f64::from(byte)),
            );
        }
        return;
    }
    match source {
        Value::Object(object) => {
            let object = object.borrow();
            let request = object.request();
            let entries: Vec<(JsString, Value)> = object
                .entries()
                // Of a request only the application's own: the rest is refused when read.
                .filter(|(key, _)| request.is_none_or(|f| !crate::request::has(f, key)))
                .map(|(key, value)| (key.clone(), value.clone()))
                .collect();
            drop(object);
            if let Some(fastify) = request {
                target.make_request(fastify);
            }
            for (key, value) in entries {
                target.set(key, value);
            }
        }
        Value::Array(items) => {
            let items: Vec<Value> = items.borrow().clone();
            for (index, value) in items.into_iter().enumerate() {
                target.set(JsString::from(index.to_string().as_str()), value);
            }
        }
        Value::String(text) => {
            for (index, &unit) in text.units().iter().enumerate() {
                target.set(
                    JsString::from(index.to_string().as_str()),
                    Value::String(JsString::from_units(vec![unit])),
                );
            }
        }
        _ => {}
    }
}

/// The `TypeError` for `receiver.method(...)` when `receiver` is not an array. `callee`
/// is the callee's source text, which V8 puts in its message.
fn not_an_array(receiver: &Value, method: &str, callee: &str) -> TypeError {
    match receiver {
        Value::Undefined => TypeError(format!(
            "Cannot read properties of undefined (reading '{method}')"
        )),
        Value::Null => TypeError(format!(
            "Cannot read properties of null (reading '{method}')"
        )),
        _ => TypeError(format!("{callee} is not a function")),
    }
}

/// Reads `object.method` before a call: `null` and `undefined` throw here, before the
/// arguments are evaluated, as in JavaScript.
pub fn method_of(object: &Value, method: &str) -> Result<(), TypeError> {
    if object.is_nullish() {
        return Err(not_an_array(object, method, ""));
    }
    Ok(())
}

/// `array.push(...items)`: the new length.
pub fn push(array: &Value, callee: &str, items: Vec<Value>) -> Result<Value, TypeError> {
    let Value::Array(target) = array else {
        return Err(not_an_array(array, "push", callee));
    };
    let mut target = target.borrow();
    target.extend(items);
    Ok(Value::Number(target.len() as f64))
}

/// The callbacks of `find`, `findIndex`, `filter` and `map` get `(element, index,
/// array)` and may throw (`E` is what the translated code throws).
///
/// Visits `array[0..len]` with `len` read once at the start, as the spec's array
/// methods do; an element is read again right before its call, so the callback sees
/// earlier writes. The array is never borrowed while the callback runs.
///
/// A callback can shorten the array (`pop`, `splice`): an index past the current end
/// is a hole then, which `filter`, `map` and `some` skip (`HasProperty`) and
/// `find`/`findIndex` (`all`) visit as `undefined`.
fn each<E: From<TypeError>>(
    array: &Value,
    method: &str,
    callee: &str,
    all: bool,
    mut visit: impl FnMut(usize, Option<Value>) -> Result<bool, E>,
) -> Result<(), E> {
    let Value::Array(items) = array else {
        return Err(not_an_array(array, method, callee).into());
    };
    let len = items.borrow().len();
    for index in 0..len {
        let item = items.borrow().get(index).cloned();
        if item.is_none() && !all {
            if !visit(index, None)? {
                break;
            }
            continue;
        }
        if !visit(index, Some(item.unwrap_or(Value::Undefined)))? {
            break;
        }
    }
    Ok(())
}

/// `array.find(callback)`
pub fn find<E: From<TypeError>>(
    array: &Value,
    callee: &str,
    mut callback: impl FnMut(Value, Value, Value) -> Result<Value, E>,
) -> Result<Value, E> {
    let mut found = Value::Undefined;
    each::<E>(array, "find", callee, true, |index, item| {
        let item = item.unwrap_or(Value::Undefined);
        if callback(item.clone(), Value::Number(index as f64), array.clone())?.truthy() {
            found = item;
            return Ok(false);
        }
        Ok(true)
    })?;
    Ok(found)
}

/// `array.findIndex(callback)`
pub fn find_index<E: From<TypeError>>(
    array: &Value,
    callee: &str,
    mut callback: impl FnMut(Value, Value, Value) -> Result<Value, E>,
) -> Result<Value, E> {
    let mut found = -1.0;
    each::<E>(array, "findIndex", callee, true, |index, item| {
        let item = item.unwrap_or(Value::Undefined);
        if callback(item, Value::Number(index as f64), array.clone())?.truthy() {
            found = index as f64;
            return Ok(false);
        }
        Ok(true)
    })?;
    Ok(Value::Number(found))
}

/// `array.filter(callback)`: a new array.
pub fn filter<E: From<TypeError>>(
    array: &Value,
    callee: &str,
    mut callback: impl FnMut(Value, Value, Value) -> Result<Value, E>,
) -> Result<Value, E> {
    let mut kept = Vec::new();
    each::<E>(array, "filter", callee, false, |index, item| {
        let Some(item) = item else {
            return Ok(true);
        };
        if callback(item.clone(), Value::Number(index as f64), array.clone())?.truthy() {
            kept.push(item);
        }
        Ok(true)
    })?;
    Ok(Value::array(kept))
}

/// `array.some(callback)`
pub fn some<E: From<TypeError>>(
    array: &Value,
    callee: &str,
    mut callback: impl FnMut(Value, Value, Value) -> Result<Value, E>,
) -> Result<Value, E> {
    let mut found = false;
    each::<E>(array, "some", callee, false, |index, item| {
        let Some(item) = item else {
            return Ok(true);
        };
        if callback(item, Value::Number(index as f64), array.clone())?.truthy() {
            found = true;
            return Ok(false);
        }
        Ok(true)
    })?;
    Ok(Value::Bool(found))
}

/// `isNaN(value)`
pub fn is_nan(value: &Value) -> Result<Value, TypeError> {
    Ok(Value::Bool(value.to_number()?.is_nan()))
}

/// `parseInt(value, 10)` (`radix_ten`) or `parseInt(value)`: leading white space, a
/// sign, then the longest run of digits; `NaN` without any.
pub fn parse_int(value: &Value, radix_ten: bool) -> Result<Value, Thrown> {
    let text = value.to_js_string()?;
    let units = number::trim_start(text.units());
    let (negative, rest) = match units.first() {
        Some(&u) if u == u16::from(b'-') => (true, &units[1..]),
        Some(&u) if u == u16::from(b'+') => (false, &units[1..]),
        _ => (false, units),
    };
    let hex = !radix_ten
        && rest.len() >= 2
        && rest[0] == u16::from(b'0')
        && (rest[1] == u16::from(b'x') || rest[1] == u16::from(b'X'));
    let magnitude = if hex {
        let digits: Vec<u32> = rest[2..]
            .iter()
            .map_while(|&u| char::from_u32(u32::from(u)).and_then(|c| c.to_digit(16)))
            .collect();
        if digits.is_empty() {
            f64::NAN
        } else if digits.len() > 13 {
            return Err(Thrown::unsupported(
                "`parseInt` of a hexadecimal number above 2^52".to_owned(),
            ));
        } else {
            digits.iter().fold(0u64, |n, &d| n * 16 + u64::from(d)) as f64
        }
    } else {
        let digits: Vec<u16> = rest
            .iter()
            .copied()
            .take_while(|&u| (0x30..=0x39).contains(&u))
            .collect();
        if digits.is_empty() {
            f64::NAN
        } else {
            // A run of decimal digits reads as `Number()` reads it (exactly rounded).
            number::from_js_string(&JsString::from_units(digits))
        }
    };
    Ok(Value::Number(if negative { -magnitude } else { magnitude }))
}

/// `array.map(callback)`: a new array.
pub fn map<E: From<TypeError>>(
    array: &Value,
    callee: &str,
    mut callback: impl FnMut(Value, Value, Value) -> Result<Value, E>,
) -> Result<Value, E> {
    let mut mapped = Vec::new();
    each::<E>(array, "map", callee, false, |index, item| {
        let Some(item) = item else {
            // V8 leaves a hole in the new array; arrays here have none.
            return Err(TypeError::refusal(&Thrown::unsupported(
                "`map()` of an array its callback shortened (V8 leaves holes in the result)"
                    .to_owned(),
            ))
            .into());
        };
        mapped.push(callback(item, Value::Number(index as f64), array.clone())?);
        Ok(true)
    })?;
    Ok(Value::array(mapped))
}
