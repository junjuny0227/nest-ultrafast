//! fast-querystring 1.1's `parse()`: `request.query` on Fastify, and form bodies. Flat
//! keys (`a[b]` is one), repeated ones in an array, and text that does not decode kept as
//! it came.

use crate::js::{JsString, Object, Value, uri};

/// `request.query`: a plain `{}` without a query string, as find-my-way makes it.
pub fn of_request(input: &JsString) -> Object {
    if input.units().is_empty() {
        Object::new()
    } else {
        parse(input)
    }
}

/// `parse(input)`.
pub fn parse(input: &JsString) -> Object {
    let mut result = Object::with_null_prototype_of("Empty <[Object: null prototype] {}>");
    let (amp, eq, plus, percent) = (
        u16::from(b'&'),
        u16::from(b'='),
        u16::from(b'+'),
        u16::from(b'%'),
    );
    let text = |units: &[u16], decode: bool| -> JsString {
        let spaced: Vec<u16> = units
            .iter()
            .map(|unit| {
                if *unit == plus {
                    u16::from(b' ')
                } else {
                    *unit
                }
            })
            .collect();
        let raw = JsString::from_units(spaced);
        if !decode {
            return raw;
        }
        // `fastDecode(text) || text`
        uri::decode_uri_component(&raw).unwrap_or(raw)
    };
    for pair in input.units().split(|unit| *unit == amp) {
        let at = pair.iter().position(|unit| *unit == eq);
        let (key, value) = match at {
            Some(at) => (&pair[..at], &pair[at + 1..]),
            None if pair.is_empty() => continue,
            None => (pair, &[][..]),
        };
        let key = text(key, key.contains(&percent));
        let value = Value::String(text(value, value.contains(&percent)));
        match result.get_mut(&key) {
            None => result.set(key, value),
            Some(Value::Array(items)) => items.borrow().push(value),
            Some(current) => {
                let first = std::mem::replace(current, Value::Undefined);
                *current = Value::array(vec![first, value]);
            }
        }
    }
    result
}
