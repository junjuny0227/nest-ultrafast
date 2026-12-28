//! The value operations of everyday syntax: `for...of`, array spreads and array
//! patterns (an array's iterator, read live), object patterns (the check before the
//! first read, `...rest`), `typeof`, `instanceof` and `== null`.
//!
//! The values of translated code are never generators or functions, so the iterable
//! ones are exactly arrays, strings, `Map`s, `Set`s and their iterators, and `typeof`
//! has six answers. [`iterable`] gives an array (read live by index) for an array or a
//! string, and an iterator object ([`super::collections`]) for the others; [`has_next`],
//! [`element`] and [`rest_from`] step either.

use super::{JsString, Object, TypeError, Value, collections, number, spread_into};

/// `value == null` (or `== undefined`): `true` for exactly `null` and `undefined`.
pub fn is_nullish(value: &Value) -> Value {
    Value::Bool(value.is_nullish())
}

/// `typeof value`
pub fn type_of(value: &Value) -> Value {
    Value::str(match value {
        Value::Undefined => "undefined",
        Value::Bool(_) => "boolean",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        // A caught string is held by an object that stands for it.
        Value::Object(object)
            if matches!(
                object.borrow().thrown().map(|thrown| &**thrown),
                Some(crate::exception::Thrown::String(_))
            ) =>
        {
            "string"
        }
        Value::Object(object) if object.borrow().function().is_some() => "function",
        class if super::node::is_class(class) => "function",
        Value::Null
        | Value::Array(_)
        | Value::Object(_)
        | Value::Promise(_)
        | Value::Observable(_) => "object",
    })
}

/// `value instanceof X`: `classes` are the names of `X` and of every class of the
/// application that extends it (the prototype chain an instance can have; the frontend
/// makes sure no other class has one of these names): an entity created with `new`, a
/// DTO that `ValidationPipe` built. `None` is `Array`.
/// `value instanceof Date` (and later the other built-in classes, by name).
pub fn instance_of_builtin(value: &Value, class: &str) -> Value {
    let collection = |set: bool| match value {
        Value::Object(object) => {
            let object = object.borrow();
            object.collection().is_some() && object.is_set() == set
        }
        _ => false,
    };
    Value::Bool(match class {
        "Date" => value.date_value().is_some(),
        "Map" => collection(false),
        "Set" => collection(true),
        "Object" => match value {
            Value::Object(object) => !object.borrow().has_null_prototype(),
            Value::Array(_) | Value::Promise(_) | Value::Observable(_) => true,
            _ => false,
        },
        _ => false,
    })
}

pub fn instance_of(value: &Value, classes: Option<&[&str]>) -> Value {
    Value::Bool(match (value, classes) {
        (Value::Array(_), None) => true,
        (Value::Object(object), Some(names)) => object
            .borrow()
            .class_name()
            .is_some_and(|name| names.contains(&name)),
        _ => false,
    })
}

/// `value instanceof <name>` of `Error`, `TypeError`, `RangeError` or an HttpException
/// class: only a caught error is one.
pub fn instance_of_error(value: &Value, name: &str) -> Value {
    Value::Bool(
        crate::exception::caught_error(value).is_some_and(|thrown| thrown.is_instance_of(name)),
    )
}

/// The elements an iterator of `value` yields: an array is iterated live (the array
/// itself: each step reads its length and the element again), a string by code points.
/// Anything else throws: `message`, or V8's message that names the value's type when
/// the source gives no name (`number 5 is not iterable (cannot read property
/// Symbol(Symbol.iterator))`). A message that starts with `...` is the source of the last
/// argument of a call, `f(...source)`, for which V8 has texts of its own.
pub fn iterable(value: &Value, message: Option<&str>) -> Result<Value, TypeError> {
    match value {
        Value::Array(_) => Ok(value.clone()),
        Value::String(text) => {
            let units = text.units();
            let mut points = Vec::new();
            let mut i = 0;
            while i < units.len() {
                let pair = (0xD800..0xDC00).contains(&units[i])
                    && units
                        .get(i + 1)
                        .is_some_and(|next| (0xDC00..0xE000).contains(next));
                let end = if pair { i + 2 } else { i + 1 };
                points.push(Value::String(JsString::from_units(units[i..end].to_vec())));
                i = end;
            }
            Ok(Value::array(points))
        }
        // `map[Symbol.iterator]()` is `entries()`, a `Set`'s is `values()`; an iterator's
        // is the iterator itself.
        Value::Object(object) if iterator_kind(object).is_some() => {
            Ok(match iterator_kind(object) {
                Some(Some(set)) => collections::iterator(
                    object,
                    if set {
                        collections::Kind::Values
                    } else {
                        collections::Kind::Entries
                    },
                ),
                _ => value.clone(),
            })
        }
        _ => Err(TypeError(match message {
            Some(message) => match (message.strip_prefix("..."), value) {
                (Some(source), Value::Undefined) => {
                    format!("{source} is not iterable (cannot read property undefined)")
                }
                (Some(source), Value::Null) => {
                    format!("{source} is not iterable (cannot read property null)")
                }
                (Some(_), _) => {
                    "Spread syntax requires ...iterable[Symbol.iterator] to be a function"
                        .to_owned()
                }
                (None, _) => message.to_owned(),
            },
            None => format!(
                "{} is not iterable (cannot read property Symbol(Symbol.iterator))",
                describe(value)
            ),
        })),
    }
}

/// `Some(Some(set))` for a `Map` or `Set`, `Some(None)` for one of their iterators.
fn iterator_kind(object: &std::sync::Arc<super::Shared<Object>>) -> Option<Option<bool>> {
    let object = object.borrow();
    if object.collection().is_some() {
        Some(Some(object.is_set()))
    } else if object.cursor().is_some() {
        Some(None)
    } else {
        None
    }
}

/// Whether what [`iterable`] returned has an element at `index`: an array is read
/// live (its length now), an iterator steps to its next live entry without taking it.
pub fn has_next(iterable: &Value, index: &Value) -> Result<bool, TypeError> {
    Ok(match iterable {
        Value::Array(items) => index.to_number()? < items.borrow().len() as f64,
        other => collections::has_next(other),
    })
}

/// How V8 names a value it cannot iterate when the source gives no name.
fn describe(value: &Value) -> String {
    match value {
        Value::Undefined => "undefined".to_owned(),
        Value::Null => "object null".to_owned(),
        Value::Bool(b) => format!("boolean {b}"),
        Value::Number(n) => format!("number {}", number::to_string(*n)),
        _ => "object".to_owned(),
    }
}

/// `array[index]` of what [`iterable`] returned; past the end is `undefined` (the
/// iterator is done).
///
/// An iterator ignores `index`: it yields its next value (`undefined` once done). The
/// frontend reads every element of a pattern over a value that may be one, holes
/// included, so the reads are the iterator's steps in order.
pub fn element(array: &Value, index: &Value) -> Result<Value, TypeError> {
    if let Value::Object(_) = array {
        return Ok(collections::step(array).unwrap_or(Value::Undefined));
    }
    let index = index.to_number()?;
    Ok(match array {
        Value::Array(items) if index >= 0.0 && index.fract() == 0.0 => items
            .borrow()
            .get(index as usize)
            .cloned()
            .unwrap_or(Value::Undefined),
        _ => array.get(&JsString::from(number::to_string(index)))?,
    })
}

/// The elements of `array` from `start` on, as a new array (a rest element, or the copy
/// a spread takes when it is evaluated).
pub fn rest_from(array: &Value, start: u32) -> Value {
    let items = match array {
        Value::Array(items) => items
            .borrow()
            .get(start as usize..)
            .map(<[Value]>::to_vec)
            .unwrap_or_default(),
        // An iterator: everything it still yields.
        other => std::iter::from_fn(|| collections::step(other)).collect(),
    };
    Value::array(items)
}

/// One array of the elements of `arrays`, in order.
pub fn concat(arrays: &[Value]) -> Value {
    let mut out = Vec::new();
    for array in arrays {
        if let Value::Array(items) = array {
            out.extend(items.borrow().iter().cloned());
        }
    }
    Value::array(out)
}

/// `{ a, b, ...rest } = source`: a new object with the own enumerable properties of
/// `source` except `excluded` (`CopyDataProperties`; a getter of an entity class is not
/// an own property).
pub fn object_rest(source: &Value, excluded: &[&str]) -> Value {
    let mut copied = Object::new();
    spread_into(&mut copied, source);
    for key in excluded {
        copied.remove(&JsString::from(*key));
    }
    Value::from_object(copied)
}

/// An object pattern reads nothing from `null` or `undefined`: V8's `TypeError`, naming
/// the pattern's first `property` and the destructured expression's source `text` (a
/// parameter has none: V8 names the value).
pub fn coercible(
    value: &Value,
    property: Option<&str>,
    text: Option<&str>,
) -> Result<(), TypeError> {
    let kind = match value {
        Value::Undefined => "undefined",
        Value::Null => "null",
        _ => return Ok(()),
    };
    let text = text.unwrap_or(if kind == "null" {
        "object null"
    } else {
        "undefined"
    });
    Err(TypeError(match property {
        Some(property) => {
            format!("Cannot destructure property '{property}' of '{text}' as it is {kind}.")
        }
        None => format!("Cannot destructure '{text}' as it is {kind}."),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(value: &Value) -> Vec<String> {
        let Value::Array(items) = value else {
            panic!("not an array")
        };
        items
            .borrow()
            .iter()
            .map(|v| v.to_js_string().unwrap().to_string_lossy())
            .collect()
    }

    #[test]
    fn strings_iterate_by_code_points() {
        let points = iterable(&Value::str("a😀b"), None).unwrap();
        assert_eq!(strings(&points), ["a", "😀", "b"]);
        let lone = Value::String(JsString::from_units(vec![0xD800, 0x61]));
        assert_eq!(iterable(&lone, None).map(|v| strings(&v).len()), Ok(2));
    }

    #[test]
    fn messages_of_what_is_not_iterable() {
        let message = |v: Value| iterable(&v, None).unwrap_err().0;
        assert_eq!(
            message(Value::Number(5.0)),
            "number 5 is not iterable (cannot read property Symbol(Symbol.iterator))"
        );
        assert_eq!(
            message(Value::Null),
            "object null is not iterable (cannot read property Symbol(Symbol.iterator))"
        );
        assert_eq!(
            message(Value::object(vec![])),
            "object is not iterable (cannot read property Symbol(Symbol.iterator))"
        );
        assert_eq!(
            iterable(&Value::Undefined, Some("x is not iterable"))
                .unwrap_err()
                .0,
            "x is not iterable"
        );
    }

    #[test]
    fn coercible_names_the_property_and_the_value() {
        let error = |v: Value, p, t| coercible(&v, p, t).unwrap_err().0;
        assert_eq!(
            error(Value::Undefined, Some("a"), Some("u")),
            "Cannot destructure property 'a' of 'u' as it is undefined."
        );
        assert_eq!(
            error(Value::Null, Some("a"), None),
            "Cannot destructure property 'a' of 'object null' as it is null."
        );
        assert_eq!(
            error(Value::Undefined, None, Some("u")),
            "Cannot destructure 'u' as it is undefined."
        );
        assert!(coercible(&Value::Number(0.0), Some("a"), None).is_ok());
    }

    #[test]
    fn type_of_every_kind() {
        let kinds: Vec<String> = [
            Value::Undefined,
            Value::Null,
            Value::Bool(true),
            Value::Number(1.0),
            Value::str("s"),
            Value::array(vec![]),
            Value::object(vec![]),
        ]
        .iter()
        .map(|v| type_of(v).to_js_string().unwrap().to_string_lossy())
        .collect();
        assert_eq!(
            kinds,
            [
                "undefined",
                "object",
                "boolean",
                "number",
                "string",
                "object",
                "object"
            ]
        );
    }

    #[test]
    fn rest_copies_and_skips() {
        let array = Value::array(vec![Value::Number(1.0), Value::Number(2.0)]);
        assert_eq!(strings(&rest_from(&array, 1)), ["2"]);
        assert_eq!(strings(&rest_from(&array, 5)), Vec::<String>::new());
        assert_eq!(
            strings(&concat(&[array.clone(), array])),
            ["1", "2", "1", "2"]
        );
        let object = Value::object(vec![("a", Value::Number(1.0)), ("b", Value::Null)]);
        let rest = object_rest(&object, &["a"]);
        assert!(
            rest.get(&JsString::from("a"))
                .unwrap()
                .strict_equals(&Value::Undefined)
        );
        assert!(
            rest.get(&JsString::from("b"))
                .unwrap()
                .strict_equals(&Value::Null)
        );
    }
}
