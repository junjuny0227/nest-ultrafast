//! `req.body` of a multipart request as multer 2.5.0 builds it: append-field 1.0.0
//! (`appendField(req.body, fieldname, value)`, ported from `lib/parse-path.js` and
//! `lib/set-value.js`), then what @nestjs/platform-express does once multer is done:
//! `closeArrayGaps()` and, from 12.6.1, the `__proto__` / `constructor.prototype` check
//! (`hasPrototypeKey()`).
//!
//! The body is built as a tree first, because append-field's arrays can be sparse
//! (`tags[3]` makes an array of length 4 with three holes) until Nest closes the gaps;
//! the runtime's arrays are dense. Every object of the body has no prototype
//! (`Object.create(null)`); arrays are plain arrays.

use std::collections::BTreeMap;

use crate::js::{JsString, Object, Value, number};

/// A value of the body: a field's value (`undefined` when busboy could not decode it),
/// an array or an object.
#[derive(Clone, Debug, PartialEq)]
pub enum Node {
    Undefined,
    Str(JsString),
    Array(Arr),
    Object(Obj),
}

/// An array, by index: the indexes up to `length` that are not set are holes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Arr {
    length: u64,
    items: BTreeMap<u32, Node>,
}

/// An object without a prototype, its keys in the order they were added.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Obj {
    entries: Vec<(JsString, Node)>,
}

impl Obj {
    pub fn new() -> Obj {
        Obj::default()
    }

    fn get(&self, key: &JsString) -> Option<&Node> {
        self.entries.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }

    fn get_mut(&mut self, key: &JsString) -> Option<&mut Node> {
        self.entries
            .iter_mut()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v)
    }

    /// `obj[key] = value`: an existing key keeps its place.
    fn set(&mut self, key: JsString, value: Node) {
        match self.get_mut(&key) {
            Some(slot) => *slot = value,
            None => self.entries.push((key, value)),
        }
    }
}

/// Why `appendField()` did not add the value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failed {
    /// It threw (multer then fails with `INVALID_FIELD_NAME`).
    Threw,
    /// A number key of an array that is not an array index (`a[4294967295]`): JavaScript
    /// adds a property to the array, which the runtime's arrays do not have.
    NotAnIndex,
}

/// The largest array length (`2 ** 32 - 1`).
const MAX_LENGTH: u64 = 4_294_967_295;

#[derive(Clone, Debug, PartialEq)]
enum StepKey {
    Str(JsString),
    /// `parseInt(digits, 10)`
    Num(f64),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Object,
    Array,
}

#[derive(Clone, Debug)]
struct Step {
    key: StepKey,
    next: Option<Kind>,
    last: bool,
    append: bool,
}

/// `parsePath(key)` of append-field.
fn parse_path(key: &JsString) -> Vec<Step> {
    let units = key.units();
    let failure = || {
        vec![Step {
            key: StepKey::Str(key.clone()),
            next: None,
            last: true,
            append: false,
        }]
    };
    let open = u16::from(b'[');
    let close = u16::from(b']');
    // `/^[^\[]*/`
    let first_len = units.iter().position(|&u| u == open).unwrap_or(units.len());
    if first_len == 0 {
        return failure();
    }
    let mut steps = vec![Step {
        key: StepKey::Str(JsString::from_units(units[..first_len].to_vec())),
        next: None,
        last: false,
        append: false,
    }];
    let len = units.len();
    let mut pos = first_len;
    while pos < len {
        if units[pos] == open && units.get(pos + 1) == Some(&close) {
            pos += 2;
            steps.last_mut().expect("one step at least").append = true;
            if pos != len {
                return failure();
            }
            continue;
        }
        // `/^\[(\d+)\]/`
        if units[pos] == open {
            let digits = units[pos + 1..]
                .iter()
                .take_while(|&&u| (u16::from(b'0')..=u16::from(b'9')).contains(&u))
                .count();
            if digits > 0 && units.get(pos + 1 + digits) == Some(&close) {
                let text = String::from_utf16_lossy(&units[pos + 1..pos + 1 + digits]);
                pos += digits + 2;
                steps.last_mut().expect("one step at least").next = Some(Kind::Array);
                steps.push(Step {
                    key: StepKey::Num(text.parse::<f64>().expect("ASCII digits")),
                    next: None,
                    last: false,
                    append: false,
                });
                continue;
            }
            // `/^\[([^\]]+)\]/`
            let inner = units[pos + 1..].iter().take_while(|&&u| u != close).count();
            if inner > 0 && units.get(pos + 1 + inner) == Some(&close) {
                let name = JsString::from_units(units[pos + 1..pos + 1 + inner].to_vec());
                pos += inner + 2;
                steps.last_mut().expect("one step at least").next = Some(Kind::Object);
                steps.push(Step {
                    key: StepKey::Str(name),
                    next: None,
                    last: false,
                    append: false,
                });
                continue;
            }
        }
        return failure();
    }
    steps.last_mut().expect("one step at least").last = true;
    steps
}

/// A key of `context`: a string for an object, an index for an array.
#[derive(Clone, Debug)]
enum Key {
    Str(JsString),
    Index(u32),
}

fn key_for(context: &Node, key: &StepKey) -> Result<Key, Failed> {
    match (context, key) {
        (Node::Array(_), StepKey::Num(n)) if *n < MAX_LENGTH as f64 => Ok(Key::Index(*n as u32)),
        (Node::Array(_), _) => Err(Failed::NotAnIndex),
        (_, StepKey::Str(s)) => Ok(Key::Str(s.clone())),
        (_, StepKey::Num(n)) => Ok(Key::Str(JsString::from(number::to_string(*n).as_str()))),
    }
}

fn get<'a>(context: &'a Node, key: &Key) -> Option<&'a Node> {
    match (context, key) {
        (Node::Object(obj), Key::Str(k)) => obj.get(k),
        (Node::Array(arr), Key::Index(i)) => arr.items.get(i),
        _ => None,
    }
}

fn get_mut<'a>(context: &'a mut Node, key: &Key) -> Option<&'a mut Node> {
    match (context, key) {
        (Node::Object(obj), Key::Str(k)) => obj.get_mut(k),
        (Node::Array(arr), Key::Index(i)) => arr.items.get_mut(i),
        _ => None,
    }
}

fn put(context: &mut Node, key: &Key, value: Node) {
    match (context, key) {
        (Node::Object(obj), Key::Str(k)) => obj.set(k.clone(), value),
        (Node::Array(arr), Key::Index(i)) => {
            arr.items.insert(*i, value);
            arr.length = arr.length.max(u64::from(*i) + 1);
        }
        _ => unreachable!("keys are made for their container"),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Type {
    Undefined,
    Array,
    Object,
    Scalar,
}

fn value_type(value: Option<&Node>) -> Type {
    match value {
        None | Some(Node::Undefined) => Type::Undefined,
        Some(Node::Array(_)) => Type::Array,
        Some(Node::Object(_)) => Type::Object,
        Some(Node::Str(_)) => Type::Scalar,
    }
}

/// `appendField(store, key, value)`
pub fn append_field(store: &mut Node, key: &JsString, value: Node) -> Result<(), Failed> {
    let steps = parse_path(key);
    let mut context = store;
    for step in &steps {
        let key = key_for(context, &step.key)?;
        if step.last {
            return set_last_value(context, &key, step.append, value);
        }
        context = set_value(context, &key, step.next)?;
    }
    unreachable!("the last step sets the value")
}

fn set_last_value(context: &mut Node, key: &Key, append: bool, value: Node) -> Result<(), Failed> {
    match value_type(get(context, key)) {
        Type::Undefined => {
            let value = if append {
                let mut arr = Arr::default();
                arr.items.insert(0, value);
                arr.length = 1;
                Node::Array(arr)
            } else {
                value
            };
            put(context, key, value);
        }
        Type::Array => {
            let Some(Node::Array(arr)) = get_mut(context, key) else {
                unreachable!("an array")
            };
            if arr.length >= MAX_LENGTH {
                // `push()` sets the element, then throws on the length.
                return Err(Failed::Threw);
            }
            arr.items.insert(arr.length as u32, value);
            arr.length += 1;
        }
        Type::Object => {
            let current = get_mut(context, key).expect("an object");
            return set_last_value(current, &Key::Str(JsString::new()), false, value);
        }
        Type::Scalar => {
            let current = get(context, key).cloned().expect("a value");
            let mut arr = Arr::default();
            arr.items.insert(0, current);
            arr.items.insert(1, value);
            arr.length = 2;
            put(context, key, Node::Array(arr));
        }
    }
    Ok(())
}

fn set_value<'a>(
    context: &'a mut Node,
    key: &Key,
    next: Option<Kind>,
) -> Result<&'a mut Node, Failed> {
    match value_type(get(context, key)) {
        Type::Undefined => {
            let fresh = if next == Some(Kind::Array) {
                Node::Array(Arr::default())
            } else {
                Node::Object(Obj::new())
            };
            put(context, key, fresh);
        }
        Type::Object => {}
        Type::Array => {
            if next != Some(Kind::Array) {
                let Some(Node::Array(arr)) = get(context, key).cloned() else {
                    unreachable!("an array")
                };
                // `currentValue.forEach((item, i) => { if (item !== undefined) obj['' + i] = item })`
                let mut obj = Obj::new();
                for (index, item) in arr.items {
                    if item != Node::Undefined {
                        obj.set(JsString::from(index.to_string().as_str()), item);
                    }
                }
                put(context, key, Node::Object(obj));
            }
        }
        Type::Scalar => {
            let current = get(context, key).cloned().expect("a value");
            let mut obj = Obj::new();
            obj.set(JsString::new(), current);
            put(context, key, Node::Object(obj));
        }
    }
    Ok(get_mut(context, key).expect("set above"))
}

/// Whether any object of the body has an own `__proto__` key, or an own `constructor`
/// key whose value is an object with an own `prototype` key (`hasPrototypeKey()`).
pub fn has_prototype_key(node: &Node) -> bool {
    match node {
        Node::Object(obj) => {
            if obj.get(&JsString::from("__proto__")).is_some() {
                return true;
            }
            if let Some(Node::Object(constructor)) = obj.get(&JsString::from("constructor"))
                && constructor.get(&JsString::from("prototype")).is_some()
            {
                return true;
            }
            obj.entries
                .iter()
                .any(|(_, value)| has_prototype_key(value))
        }
        Node::Array(arr) => arr.items.values().any(has_prototype_key),
        Node::Undefined | Node::Str(_) => false,
    }
}

/// The body as the runtime's values, after `closeArrayGaps()`: each array holds its
/// values in index order, without the holes.
pub fn to_value(node: &Node) -> Value {
    match node {
        Node::Undefined => Value::Undefined,
        Node::Str(s) => Value::String(s.clone()),
        Node::Array(arr) => Value::array(arr.items.values().map(to_value).collect()),
        Node::Object(obj) => {
            let mut object = Object::with_null_prototype();
            for (key, value) in &obj.entries {
                object.set(key.clone(), to_value(value));
            }
            Value::from_object(object)
        }
    }
}

/// `fieldname.split('[').length - 1`: how deeply a field name nests.
pub fn nesting(name: &JsString) -> usize {
    name.units()
        .iter()
        .filter(|&&u| u == u16::from(b'['))
        .count()
}

/// `exceedsArrayIndexLimit(fieldname, limit)` of multer 2.5.0: for a name append-field
/// reads as a bracket path (`/^[^[]+(?:\[[^\]]+\])*(?:\[\])?$/`), whether a `[digits]`
/// group (`/\[(\d+)\]/g`) is above `limit`. `exceeds(n)` compares.
pub fn exceeds_array_index_limit(name: &JsString, exceeds: impl Fn(f64) -> bool) -> bool {
    let units = name.units();
    let (open, close) = (u16::from(b'['), u16::from(b']'));
    let first = units.iter().position(|&u| u == open).unwrap_or(units.len());
    if first == 0 {
        return false;
    }
    let mut pos = first;
    while pos < units.len() {
        // `units[pos]` is `[`.
        if units.get(pos + 1) == Some(&close) {
            if pos + 2 != units.len() {
                return false;
            }
            break;
        }
        match units[pos + 1..].iter().position(|&u| u == close) {
            Some(inner) if inner > 0 => pos += inner + 2,
            _ => return false,
        }
        if pos < units.len() && units[pos] != open {
            return false;
        }
    }
    // `/\[(\d+)\]/g`
    let is_digit = |u: u16| (u16::from(b'0')..=u16::from(b'9')).contains(&u);
    let mut at = 0;
    while at < units.len() {
        if units[at] == open {
            let digits = units[at + 1..].iter().take_while(|&&u| is_digit(u)).count();
            if digits > 0 && units.get(at + 1 + digits) == Some(&close) {
                let text = String::from_utf16_lossy(&units[at + 1..at + 1 + digits]);
                if exceeds(text.parse::<f64>().expect("ASCII digits")) {
                    return true;
                }
                at += digits + 2;
                continue;
            }
        }
        at += 1;
    }
    false
}

/// `decodeFormDataName(str)`: `%0A`, `%0D` and `%22` (any letter case) back to the
/// characters browsers escape in names.
pub fn decode_form_data_name(name: &JsString) -> JsString {
    let units = name.units();
    let mut out = Vec::with_capacity(units.len());
    let mut i = 0;
    while i < units.len() {
        if units[i] == u16::from(b'%') {
            let pair = (units.get(i + 1).copied(), units.get(i + 2).copied());
            let decoded = match pair {
                (Some(0x30), Some(0x41 | 0x61)) => Some(u16::from(b'\n')),
                (Some(0x30), Some(0x44 | 0x64)) => Some(u16::from(b'\r')),
                (Some(0x32), Some(0x32)) => Some(u16::from(b'"')),
                _ => None,
            };
            if let Some(unit) = decoded {
                out.push(unit);
                i += 3;
                continue;
            }
        }
        out.push(units[i]);
        i += 1;
    }
    JsString::from_units(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body(fields: &[(&str, &str)]) -> Value {
        let mut store = Node::Object(Obj::new());
        for (name, value) in fields {
            append_field(
                &mut store,
                &JsString::from(*name),
                Node::Str(JsString::from(*value)),
            )
            .unwrap();
        }
        to_value(&store)
    }

    #[test]
    fn paths_build_objects_and_arrays() {
        let json = |v: &Value| {
            crate::js::json::stringify(v)
                .unwrap()
                .unwrap()
                .to_string_lossy()
        };
        assert_eq!(json(&body(&[("a", "1"), ("a", "2")])), r#"{"a":["1","2"]}"#);
        assert_eq!(
            json(&body(&[("a[b][c]", "x"), ("a[b][d]", "y")])),
            r#"{"a":{"b":{"c":"x","d":"y"}}}"#
        );
        assert_eq!(
            json(&body(&[("t[2]", "x"), ("t[0]", "y")])),
            r#"{"t":["y","x"]}"#
        );
        assert_eq!(
            json(&body(&[("t[]", "x"), ("t[]", "y")])),
            r#"{"t":["x","y"]}"#
        );
        assert_eq!(
            json(&body(&[("a", "s"), ("a[b]", "x")])),
            r#"{"a":{"":"s","b":"x"}}"#
        );
        assert_eq!(
            json(&body(&[("a[0]", "s"), ("a[b]", "x")])),
            r#"{"a":{"0":"s","b":"x"}}"#
        );
        assert_eq!(
            json(&body(&[("[x]", "1"), ("a[", "2"), ("a[]b", "3")])),
            r#"{"[x]":"1","a[":"2","a[]b":"3"}"#
        );
    }

    #[test]
    fn names_decode_and_limits_read_them() {
        assert_eq!(
            decode_form_data_name(&JsString::from("a%0Ab%0dc%22%2")),
            JsString::from("a\nb\rc\"%2")
        );
        assert!(exceeds_array_index_limit(&JsString::from("a[1001]"), |n| n > 1000.0));
        assert!(!exceeds_array_index_limit(
            &JsString::from("a[1001]x"),
            |n| n > 1000.0
        ));
        assert!(!exceeds_array_index_limit(&JsString::from("[1001]"), |n| n > 1000.0));
        assert!(!exceeds_array_index_limit(
            &JsString::from("a[x[1001]]"),
            |_| true
        ));
        assert!(exceeds_array_index_limit(
            &JsString::from("a[x[1001]"),
            |n| n > 1000.0
        ));
        assert_eq!(nesting(&JsString::from("a[b][c]")), 2);
    }
}
