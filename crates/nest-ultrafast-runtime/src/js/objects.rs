//! `Object.keys/values/entries/fromEntries/hasOwn` and `JSON.parse` /
//! `JSON.stringify(value, replacer, space)` of the built-in registry (M12 slice 4).

use super::collections::Callbacks;
use super::string_methods::to_integer;
use super::{JsString, Object, Value, json, number};
use crate::exception::Thrown;

fn arg(args: &[Value], index: usize) -> Value {
    args.get(index).cloned().unwrap_or(Value::Undefined)
}

/// `ToObject` of `null`/`undefined`: V8's text exactly (a caught one reads as in Node).
fn not_an_object() -> Thrown {
    Thrown::exact_error("TypeError: Cannot convert undefined or null to object")
}

/// The own enumerable string-keyed properties of `value` in V8's order (array indices
/// ascending first, then the other keys as they were added), as `Object.keys` sees
/// them.
pub fn own_entries(value: &Value) -> Result<Vec<(JsString, Value)>, Thrown> {
    Ok(match value {
        Value::Undefined | Value::Null => return Err(not_an_object()),
        Value::Object(object) => {
            let object = object.borrow();
            if !object.own_properties_known() {
                return Err(Thrown::unsupported(
                    "listing the own properties of an object nest-ultrafast holds by reference (an injected instance, `@Res()`, a caught error)".to_owned(),
                ));
            }
            object
                .entries()
                .map(|(key, value)| (key.clone(), value.clone()))
                .collect()
        }
        Value::Array(items) => items
            .borrow()
            .iter()
            .enumerate()
            .map(|(k, value)| (JsString::from(k.to_string().as_str()), value.clone()))
            .collect(),
        Value::String(text) => text
            .units()
            .iter()
            .enumerate()
            .map(|(k, &unit)| {
                (
                    JsString::from(k.to_string().as_str()),
                    Value::String(JsString::from_units(vec![unit])),
                )
            })
            .collect(),
        _ => Vec::new(),
    })
}

/// `Object.keys` (`"keys"`), `Object.values`, `Object.entries`, `Object.fromEntries`,
/// `Object.hasOwn`.
pub fn object_function(name: &str, args: &[Value]) -> Result<Value, Thrown> {
    let target = arg(args, 0);
    Ok(match name {
        "keys" => Value::array(
            own_entries(&target)?
                .into_iter()
                .map(|(key, _)| Value::String(key))
                .collect(),
        ),
        "values" => Value::array(
            own_entries(&target)?
                .into_iter()
                .map(|(_, value)| value)
                .collect(),
        ),
        "entries" => Value::array(
            own_entries(&target)?
                .into_iter()
                .map(|(key, value)| Value::array(vec![Value::String(key), value]))
                .collect(),
        ),
        "hasOwn" => {
            if target.is_nullish() {
                return Err(not_an_object());
            }
            let key = arg(args, 1).to_js_string()?;
            if let Value::Object(object) = &target
                && !object.borrow().own_properties_known()
            {
                return Err(Thrown::unsupported(
                    "`Object.hasOwn()` of an object nest-ultrafast holds by reference".to_owned(),
                ));
            }
            Value::Bool(target.has_own(&key))
        }
        "fromEntries" => from_entries(&target)?,
        _ => return Err(Thrown::unsupported(format!("`Object.{name}()`"))),
    })
}

/// `Object.fromEntries(iterable)`: `[key, value]` items (any object: `Get(item, '0')`,
/// `Get(item, '1')`), keys converted with `ToPropertyKey`.
fn from_entries(source: &Value) -> Result<Value, Thrown> {
    if source.is_nullish() {
        // V8's text exactly, `null` included.
        return Err(Thrown::exact_error("TypeError: undefined is not iterable"));
    }
    // `number 5 is not iterable (...)`: V8's text for what a JSON body can hold.
    let items = super::syntax::iterable(source, None)
        .map_err(|error| Thrown::exact_error(error.to_string()))?;
    let mut object = Object::new();
    let mut index = 0u32;
    while super::syntax::has_next(&items, &Value::Number(f64::from(index)))? {
        let item = super::syntax::element(&items, &Value::Number(f64::from(index)))?;
        index += 1;
        if !item.is_object() {
            return Err(Thrown::exact_error(format!(
                "TypeError: Iterator value {} is not an entry object",
                item.to_js_string()?
            )));
        }
        let key = super::get(&item, "0")?;
        let value = super::get(&item, "1")?;
        object.set(key.to_js_string()?, value);
    }
    Ok(Value::from_object(object))
}

/// `JSON.parse(text)`: V8's `SyntaxError` text exactly (tests/js_semantics.rs).
pub fn json_parse(args: &[Value]) -> Result<Value, Thrown> {
    let text = arg(args, 0).to_js_string()?;
    json::parse(&text).map_err(|message| Thrown::exact_error(format!("SyntaxError: {message}")))
}

/// `JSON.stringify(value, replacer, space)`. `function` is the replacer when the call
/// passed a function (callback 0, then `args` is `[value, space]`); else `args` is
/// `[value, replacer, space]` and an array replacer lists the keys to write.
pub fn json_stringify(
    args: &[Value],
    function: Option<&mut Callbacks<'_>>,
) -> Result<Value, Thrown> {
    let (replacer, space) = match function {
        Some(_) => (Value::Undefined, arg(args, 1)),
        None => (arg(args, 1), arg(args, 2)),
    };
    let keys = match &replacer {
        Value::Array(items) => {
            let mut list: Vec<JsString> = Vec::new();
            let items: Vec<Value> = items.borrow().clone();
            for item in items {
                let key = match item {
                    Value::String(s) => s,
                    Value::Number(n) => JsString::from(number::to_string(n)),
                    _ => continue,
                };
                if !list.contains(&key) {
                    list.push(key);
                }
            }
            Some(list)
        }
        _ => None,
    };
    let gap = match &space {
        Value::Number(_) => {
            let n = to_integer(&space)?.min(10.0);
            if n < 1.0 {
                JsString::new()
            } else {
                JsString::from(" ".repeat(n as usize).as_str())
            }
        }
        Value::String(s) => JsString::from_units(s.units().iter().take(10).copied().collect()),
        _ => JsString::new(),
    };
    let mut writer = Writer {
        keys,
        function,
        gap,
        indent: JsString::new(),
        stack: json::Ancestors::default(),
        depth: 0,
    };
    Ok(match writer.property(&JsString::new(), arg(args, 0))? {
        Some(text) => Value::String(text),
        None => Value::Undefined,
    })
}

/// The state of `JSON.stringify` (`SerializeJSONProperty` and its helpers).
struct Writer<'a, 'b> {
    keys: Option<Vec<JsString>>,
    function: Option<&'a mut Callbacks<'b>>,
    gap: JsString,
    indent: JsString,
    stack: json::Ancestors,
    /// Nesting of `property` calls: a replacer can nest without end (`(k, v) => [v]`).
    depth: usize,
}

/// How deep `JSON.stringify` with a replacer or an indentation nests: V8 recurses there,
/// and its stack is full before this (at 2,500 to 6,900 levels). Each level copies the
/// text of the ones in it, so the stack of the thread is not what should end it.
const DEPTH: usize = 10_000;

impl Writer<'_, '_> {
    fn property(&mut self, key: &JsString, value: Value) -> Result<Option<JsString>, Thrown> {
        if self.depth > DEPTH {
            return Err(crate::stack::overflow());
        }
        crate::stack::check()?;
        self.depth += 1;
        let written = self.serialize(key, value);
        self.depth -= 1;
        written
    }

    fn serialize(&mut self, key: &JsString, value: Value) -> Result<Option<JsString>, Thrown> {
        // `toJSON()`: a `Date`'s is `toISOString()`, `null` for an invalid date.
        let mut value = match value.date_value() {
            Some(time) if time.is_finite() => {
                Value::String(JsString::from(super::date::iso_string(time).as_str()))
            }
            Some(_) => Value::Null,
            None => value,
        };
        if let Value::Object(object) = &value {
            let json = {
                let object = object.borrow();
                if object.thrown().is_some() {
                    return Err(Thrown::unsupported("a caught error in JSON".to_owned()));
                }
                super::node::to_json(&object)
            };
            if let Some(json) = json {
                value = json?;
            }
        }
        if let Some(function) = self.function.as_mut() {
            value = function(0, vec![Value::String(key.clone()), value])?;
        }
        let mut out = JsString::new();
        match &value {
            Value::Undefined => return Ok(None),
            Value::Null => out.push_str("null"),
            Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
            Value::Number(n) if n.is_finite() => out.push_str(&number::to_string(*n)),
            Value::Number(_) => out.push_str("null"),
            Value::String(s) => json::quote(s, &mut out),
            Value::Array(_) => out = self.list(&value)?,
            Value::Object(_) | Value::Promise(_) | Value::Observable(_) => {
                out = self.object(&value)?
            }
        }
        Ok(Some(out))
    }

    fn enter(&mut self, value: &Value) -> Result<JsString, Thrown> {
        let address = value.address().expect("an object");
        if self.stack.contains(address) {
            return Err(Thrown::error(
                "TypeError: Converting circular structure to JSON",
            ));
        }
        self.stack.push(address);
        let stepback = self.indent.clone();
        self.indent.push_js(&self.gap.clone());
        Ok(stepback)
    }

    fn leave(
        &mut self,
        parts: Vec<JsString>,
        stepback: JsString,
        open: &str,
        close: &str,
    ) -> JsString {
        let mut out = JsString::from(open);
        if !parts.is_empty() {
            let mut separator = JsString::from(",");
            if !self.gap.is_empty() {
                separator.push_str("\n");
                separator.push_js(&self.indent);
                out.push_str("\n");
                out.push_js(&self.indent);
            }
            for (i, part) in parts.iter().enumerate() {
                if i > 0 {
                    out.push_js(&separator);
                }
                out.push_js(part);
            }
            if !self.gap.is_empty() {
                out.push_str("\n");
                out.push_js(&stepback);
            }
        }
        out.push_str(close);
        self.stack.pop();
        self.indent = stepback;
        out
    }

    fn object(&mut self, value: &Value) -> Result<JsString, Thrown> {
        let stepback = self.enter(value)?;
        let keys: Vec<JsString> = match &self.keys {
            Some(keys) => keys.clone(),
            None => match value {
                Value::Object(object) => {
                    object.borrow().entries().map(|(k, _)| k.clone()).collect()
                }
                _ => Vec::new(),
            },
        };
        let mut parts = Vec::new();
        for key in keys {
            let item = match value {
                Value::Object(object) => {
                    let own = object.borrow().get(&key).cloned();
                    match own {
                        Some(item) => item,
                        // A key of the replacer's list: a getter of the class too.
                        None => super::get(value, &key.to_string_lossy())?,
                    }
                }
                _ => Value::Undefined,
            };
            if let Some(text) = self.property(&key, item)? {
                let mut member = JsString::new();
                json::quote(&key, &mut member);
                member.push_str(if self.gap.is_empty() { ":" } else { ": " });
                member.push_js(&text);
                parts.push(member);
            }
        }
        Ok(self.leave(parts, stepback, "{", "}"))
    }

    fn list(&mut self, value: &Value) -> Result<JsString, Thrown> {
        let stepback = self.enter(value)?;
        let Value::Array(items) = value else {
            unreachable!("an array")
        };
        let len = items.borrow().len();
        let mut parts = Vec::new();
        for k in 0..len {
            let item = items.borrow().get(k).cloned().unwrap_or(Value::Undefined);
            let text = self.property(&JsString::from(k.to_string().as_str()), item)?;
            parts.push(text.unwrap_or_else(|| JsString::from("null")));
        }
        Ok(self.leave(parts, stepback, "[", "]"))
    }
}
