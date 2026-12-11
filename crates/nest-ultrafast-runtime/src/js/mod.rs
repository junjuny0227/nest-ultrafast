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

pub mod json;
pub mod number;
mod string;
pub mod uri;
mod value;

pub use string::JsString;
pub use value::{Object, TypeError, Value};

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

/// `object.key` or `object['key']`.
pub fn get(object: &Value, key: &str) -> Result<Value, TypeError> {
    object.get(&JsString::from(key))
}

/// `JSON.stringify(value)`: a string, or `undefined` for values JSON cannot represent.
pub fn json_stringify(value: &Value) -> Value {
    json::stringify(value).map_or(Value::Undefined, Value::String)
}
