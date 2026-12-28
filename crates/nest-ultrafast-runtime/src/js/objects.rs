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
        if item.address().is_none() {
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
        stack: json::Ancestors::default(),
        out: JsString::new(),
    };
    Ok(match writer.resolve(&JsString::new(), arg(args, 0))? {
        Value::Undefined => Value::Undefined,
        value => {
            writer.write(&value)?;
            Value::String(writer.out)
        }
    })
}

/// The state of `JSON.stringify` (`SerializeJSONProperty` and its helpers).
struct Writer<'a, 'b> {
    keys: Option<Vec<JsString>>,
    function: Option<&'a mut Callbacks<'b>>,
    gap: JsString,
    /// The arrays and objects around the value being written: the indentation too.
    stack: json::Ancestors,
    out: JsString,
}

/// How deep `JSON.stringify` with a replacer or an indentation goes: V8 recurses there,
/// and its stack was full after 2,500 to 6,100 levels with Node 22, 24 and 26. A replacer
/// can nest without end (`(k, v) => [v]`).
const LEVELS: usize = 7_000;

/// V8's longest string: indentation can make a long text of a short one.
const LONGEST: usize = (1 << 29) - 24;

impl Writer<'_, '_> {
    /// The value to write for `value`; `undefined` is left out by an object.
    fn resolve(&mut self, key: &JsString, value: Value) -> Result<Value, Thrown> {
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
        match self.function.as_mut() {
            Some(function) => function(0, vec![Value::String(key.clone()), value]),
            None => Ok(value),
        }
    }

    fn write(&mut self, value: &Value) -> Result<(), Thrown> {
        match value {
            Value::Undefined | Value::Null => self.out.push_str("null"),
            Value::Bool(b) => self.out.push_str(if *b { "true" } else { "false" }),
            Value::Number(n) if n.is_finite() => self.out.push_str(&number::to_string(*n)),
            Value::Number(_) => self.out.push_str("null"),
            Value::String(s) => json::quote(s, &mut self.out),
            Value::Array(items) => {
                self.enter(value, "[")?;
                let len = items.borrow().len();
                for k in 0..len {
                    let item = items.borrow().get(k).cloned().unwrap_or(Value::Undefined);
                    let item = self.resolve(&JsString::from(k.to_string().as_str()), item)?;
                    self.separate(k == 0)?;
                    crate::stack::room(|| self.write(&item))?;
                }
                self.leave(len == 0, "]")?;
            }
            Value::Object(_) | Value::Promise(_) | Value::Observable(_) => self.object(value)?,
        }
        if self.out.len() > LONGEST {
            return Err(Thrown::exact_error("RangeError: Invalid string length"));
        }
        Ok(())
    }

    fn enter(&mut self, value: &Value, open: &str) -> Result<(), Thrown> {
        let address = value.address().expect("an object");
        if self.stack.contains(address) {
            return Err(Thrown::error(
                "TypeError: Converting circular structure to JSON",
            ));
        }
        if self.stack.len() >= LEVELS {
            return Err(crate::stack::overflow());
        }
        crate::stack::check()?;
        self.stack.push(address);
        self.out.push_str(open);
        Ok(())
    }

    /// What comes before an item or a property.
    fn separate(&mut self, first: bool) -> Result<(), Thrown> {
        if !first {
            self.out.push_str(",");
        }
        self.line()
    }

    /// A new line, indented for what is in `stack`.
    fn line(&mut self) -> Result<(), Thrown> {
        if self.gap.is_empty() {
            return Ok(());
        }
        if self.out.len() + self.stack.len() * self.gap.len() > LONGEST {
            return Err(Thrown::exact_error("RangeError: Invalid string length"));
        }
        self.out.push_str("\n");
        for _ in 0..self.stack.len() {
            self.out.push_js(&self.gap);
        }
        Ok(())
    }

    fn leave(&mut self, empty: bool, close: &str) -> Result<(), Thrown> {
        self.stack.pop();
        if !empty {
            self.line()?;
        }
        self.out.push_str(close);
        Ok(())
    }

    fn object(&mut self, value: &Value) -> Result<(), Thrown> {
        self.enter(value, "{")?;
        let keys: Vec<JsString> = match &self.keys {
            Some(keys) => keys.clone(),
            None => match value {
                Value::Object(object) => {
                    object.borrow().entries().map(|(k, _)| k.clone()).collect()
                }
                _ => Vec::new(),
            },
        };
        let mut empty = true;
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
            let item = self.resolve(&key, item)?;
            if matches!(item, Value::Undefined) {
                continue;
            }
            self.separate(empty)?;
            empty = false;
            json::quote(&key, &mut self.out);
            self.out
                .push_str(if self.gap.is_empty() { ":" } else { ": " });
            crate::stack::room(|| self.write(&item))?;
        }
        self.leave(empty, "}")
    }
}
