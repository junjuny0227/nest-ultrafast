//! `console.log` and `console.error`: Node's `util.format` and `util.inspect` with the
//! options `console` uses when stdout is not a terminal (no colors, `depth: 2`,
//! `breakLength: 80`, `compact: 3`), for the values a translated program can hold.
//!
//! Ported from Node's `lib/internal/util/inspect.js` (v22): `formatValue`, `formatRaw`,
//! `formatProperty`, `groupArrayElements`, `reduceToSingleString`, `strEscape` and
//! `formatWithOptionsInternal`. One known gap: Node measures the width of non-ASCII
//! text with ICU when it lines up long arrays in columns; this uses the table Node
//! itself falls back to without ICU (full-width characters count 2, combining marks 0)
//! plus the emoji ICU calls wide, so rarer wide or zero-width characters can pad a
//! column differently.
//! `tests/js_semantics.rs` compares the output with a real Node.js process.

use std::io::Write;

use super::{JsString, TypeError, Value, json, number, promise::Promise};
use crate::exception::{Printed, Shown, Thrown};

/// `util.inspect`'s defaults (and what `console.log` passes).
const BREAK_LENGTH: usize = 80;
const COMPACT: usize = 3;
const MAX_ARRAY_LENGTH: usize = 100;
const MAX_STRING_LENGTH: usize = 10_000;
const MIN_LINE_LENGTH: usize = 16;

/// `console.log(...args)`: one line on stdout.
pub fn console_log(args: &[Value]) -> Result<Value, Thrown> {
    printable(args)?;
    let mut line = format(args)?.to_utf8();
    line.push(b'\n');
    // Node ignores a closed stdout (EPIPE) here too.
    let _ = std::io::stdout().lock().write_all(&line);
    Ok(Value::Undefined)
}

/// `console.error(...args)`: one line on stderr.
pub fn console_error(args: &[Value]) -> Result<Value, Thrown> {
    printable(args)?;
    let mut line = format(args)?.to_utf8();
    line.push(b'\n');
    let _ = std::io::stderr().lock().write_all(&line);
    Ok(Value::Undefined)
}

/// The arguments of a `console` call that holds a caught error: printed as `util.inspect`
/// prints the error without V8's stack frames, which a binary has none of
/// (docs/diagnostics.md#known-differences). Refused: an error whose text is not
/// reproduced, and a first argument with a `%` directive (`%s` and `%o` print an
/// error with other options).
fn printable(args: &[Value]) -> Result<(), Thrown> {
    if let Some(why) = args.iter().find_map(super::node::unprintable) {
        return Err(Thrown::unsupported(why));
    }
    if let Some(Value::String(format)) = args.first()
        && format.units().contains(&u16::from(b'%'))
        && args.iter().any(super::function::is_function)
    {
        return Err(Thrown::unsupported(
            "printing a function or a class with a `%` format string".to_owned(),
        ));
    }
    let mut errors = args.iter().filter_map(caught);
    let Some(first) = errors.next() else {
        return Ok(());
    };
    for thrown in std::iter::once(first).chain(errors) {
        if thrown.printed().is_none() {
            return Err(Thrown::unsupported(not_printed(&thrown)));
        }
    }
    if let Some(Value::String(format)) = args.first()
        && format.units().contains(&u16::from(b'%'))
    {
        return Err(Thrown::unsupported(
            "printing a caught error with a `%` format string".to_owned(),
        ));
    }
    Ok(())
}

/// The error a caught value holds.
fn caught(value: &Value) -> Option<std::sync::Arc<Thrown>> {
    match value {
        Value::Object(object) => object.borrow().thrown().cloned(),
        _ => None,
    }
}

/// Why printing `thrown` is refused.
pub fn not_printed(thrown: &Thrown) -> String {
    let text = match thrown {
        Thrown::Error(error) if error.unprintable().is_some() => {
            return format!(
                "printing a caught `{}`: {}",
                error.text(),
                error.unprintable().unwrap_or_default()
            );
        }
        Thrown::Error(error) => error.text().to_owned(),
        Thrown::String(text) => {
            return format!(
                "printing a caught string (`{text}`) that was thrown instead of an Error"
            );
        }
        other => other.describe(),
    };
    format!(
        "printing a caught error whose text V8 (or a package nest-ultrafast does not port) composes; the runtime's own wording is `{text}`"
    )
}

/// `util.inspect(value)` with the default options.
pub fn inspect(value: &Value) -> JsString {
    Ctx::new(2, false).format_value(value, 0)
}

/// `inspect(value, inspectOptions)` of Nest's `ConsoleLogger` without colors (`NO_COLOR`
/// set; nest-ultrafast writes no colors): `depth: 5`, `compact: false`, `breakLength:
/// Infinity`.
pub fn inspect_logged(value: &Value) -> JsString {
    let mut ctx = Ctx::new(5, false);
    ctx.compact = None;
    ctx.break_length = usize::MAX;
    ctx.format_value(value, 0)
}

/// `util.format(...args)`: `%s`, `%d`, `%i`, `%f`, `%j`, `%o`, `%O`, `%c` and `%%` in a
/// first string argument, then the remaining arguments, strings as they are and
/// everything else through `util.inspect`, separated by spaces.
pub fn format(args: &[Value]) -> Result<JsString, TypeError> {
    let mut out = JsString::new();
    let mut a = 0;
    let mut join = "";
    if let Some(Value::String(first)) = args.first() {
        if args.len() == 1 {
            return Ok(first.clone());
        }
        let units = first.units();
        let mut last = 0;
        let mut i = 0;
        while i + 1 < units.len() {
            if units[i] == u16::from(b'%') {
                i += 1;
                let next = units[i];
                if a + 1 != args.len() {
                    let piece = match u8::try_from(next).unwrap_or(0) {
                        b's' => {
                            a += 1;
                            Some(percent_s(&args[a]))
                        }
                        b'j' => {
                            a += 1;
                            Some(match json::stringify(&args[a]) {
                                Ok(Some(text)) => text,
                                Ok(None) => JsString::from("undefined"),
                                Err(_) => JsString::from("[Circular]"),
                            })
                        }
                        b'd' => {
                            a += 1;
                            Some(format_number(args[a].to_number()?))
                        }
                        b'O' => {
                            a += 1;
                            Some(inspect(&args[a]))
                        }
                        b'o' => {
                            a += 1;
                            Some(Ctx::new(4, true).format_value(&args[a], 0))
                        }
                        b'i' => {
                            a += 1;
                            Some(format_number(parse_int(&args[a].to_js_string()?)))
                        }
                        b'f' => {
                            a += 1;
                            Some(format_number(parse_float(&args[a].to_js_string()?)))
                        }
                        b'c' => {
                            a += 1;
                            Some(JsString::new())
                        }
                        b'%' => {
                            out.push_js(&JsString::from_units(units[last..i].to_vec()));
                            last = i + 1;
                            None
                        }
                        _ => None,
                    };
                    if let Some(piece) = piece {
                        if last != i - 1 {
                            out.push_js(&JsString::from_units(units[last..i - 1].to_vec()));
                        }
                        out.push_js(&piece);
                        last = i + 1;
                    }
                } else if next == u16::from(b'%') {
                    out.push_js(&JsString::from_units(units[last..i].to_vec()));
                    last = i + 1;
                }
            }
            i += 1;
        }
        if last != 0 {
            a += 1;
            join = " ";
            if last < units.len() {
                out.push_js(&JsString::from_units(units[last..].to_vec()));
            }
        }
    }
    for value in &args[a..] {
        out.push_str(join);
        match value {
            Value::String(text) => out.push_js(text),
            other => out.push_js(&inspect(other)),
        }
        join = " ";
    }
    Ok(out)
}

/// `%s`: numbers as `formatNumber`, objects (all of which have the built-in
/// `toString` here) through `inspect` with `depth: 0`, other values as `String(x)`.
fn percent_s(value: &Value) -> JsString {
    match value {
        Value::Number(n) => format_number(*n),
        Value::Array(_) | Value::Object(_) | Value::Promise(_) | Value::Observable(_) => {
            Ctx::new(0, false).format_value(value, 0)
        }
        primitive => primitive
            .to_js_string()
            .expect("primitives always convert to strings"),
    }
}

/// `formatNumber` without numeric separators: `-0` keeps its sign.
fn format_number(n: f64) -> JsString {
    if n == 0.0 && n.is_sign_negative() {
        JsString::from("-0")
    } else {
        JsString::from(number::to_string(n))
    }
}

/// `StrWhiteSpaceChar`: what `parseInt` and `parseFloat` skip at the start.
fn is_js_space(unit: u16) -> bool {
    matches!(
        unit,
        0x09 | 0x0A | 0x0B | 0x0C | 0x0D | 0x20 | 0xA0 | 0x1680 | 0x2000
            ..=0x200A | 0x2028 | 0x2029 | 0x202F | 0x205F | 0x3000 | 0xFEFF
    )
}

fn trim_start(text: &JsString) -> String {
    let units = text.units();
    let start = units
        .iter()
        .position(|&u| !is_js_space(u))
        .unwrap_or(units.len());
    // Only ASCII matters after this point; anything else ends the number.
    units[start..]
        .iter()
        .map(|&u| {
            char::from_u32(u32::from(u))
                .filter(char::is_ascii)
                .unwrap_or('\u{0}')
        })
        .collect()
}

/// `parseInt(text)` (radix 10, or 16 after `0x`).
fn parse_int(text: &JsString) -> f64 {
    let text = trim_start(text);
    let (sign, rest) = match text.as_bytes().first() {
        Some(b'-') => (-1.0, &text[1..]),
        Some(b'+') => (1.0, &text[1..]),
        _ => (1.0, &text[..]),
    };
    let (radix, rest) = match rest.get(..2) {
        Some("0x" | "0X") => (16, &rest[2..]),
        _ => (10, rest),
    };
    let digits: &str = &rest[..rest
        .find(|c: char| !c.is_digit(radix))
        .unwrap_or(rest.len())];
    if digits.is_empty() {
        return f64::NAN;
    }
    let magnitude = if radix == 10 {
        digits.parse::<f64>().unwrap_or(f64::NAN)
    } else {
        digits.chars().fold(0.0, |acc, c| {
            acc * 16.0 + f64::from(c.to_digit(16).expect("checked above"))
        })
    };
    sign * magnitude
}

/// `parseFloat(text)`: the longest prefix that is a decimal literal or `Infinity`.
fn parse_float(text: &JsString) -> f64 {
    let text = trim_start(text);
    let bytes = text.as_bytes();
    let mut end = 0;
    if matches!(bytes.first(), Some(b'+' | b'-')) {
        end = 1;
    }
    if text[end..].starts_with("Infinity") {
        return if bytes.first() == Some(&b'-') {
            f64::NEG_INFINITY
        } else {
            f64::INFINITY
        };
    }
    let digits = |from: usize| {
        bytes[from..]
            .iter()
            .take_while(|b| b.is_ascii_digit())
            .count()
    };
    let integer = digits(end);
    end += integer;
    let mut fraction = 0;
    if bytes.get(end) == Some(&b'.') {
        fraction = digits(end + 1);
        if integer > 0 || fraction > 0 {
            end += 1 + fraction;
        }
    }
    if integer == 0 && fraction == 0 {
        return f64::NAN;
    }
    if matches!(bytes.get(end), Some(b'e' | b'E')) {
        let mut exponent = end + 1;
        if matches!(bytes.get(exponent), Some(b'+' | b'-')) {
            exponent += 1;
        }
        let count = digits(exponent);
        if count > 0 {
            end = exponent + count;
        }
    }
    text[..end].parse::<f64>().unwrap_or(f64::NAN)
}

/// The internal slot of an object whose entries `inspect` prints before its properties.
enum Slot {
    None,
    Map(Vec<(Value, Value)>),
    Set(Vec<Value>),
    /// What an iterator still yields; `pairs`: `[key, value]` flattened.
    Iterator {
        pairs: bool,
        items: Vec<Value>,
    },
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Extras {
    Object,
    Array,
}

/// The state of one `inspect` call.
struct Ctx {
    depth: usize,
    show_hidden: bool,
    seen: Vec<usize>,
    /// Addresses of values found inside themselves, with their `*n` number.
    circular: Vec<usize>,
    indentation: usize,
    current_depth: usize,
    /// `compact` (`None`: `false`)
    compact: Option<usize>,
    /// `breakLength` (`usize::MAX`: `Infinity`)
    break_length: usize,
}

impl Ctx {
    fn new(depth: usize, show_hidden: bool) -> Self {
        Ctx {
            depth,
            show_hidden,
            seen: Vec::new(),
            circular: Vec::new(),
            indentation: 0,
            current_depth: 0,
            compact: Some(COMPACT),
            break_length: BREAK_LENGTH,
        }
    }

    fn format_value(&mut self, value: &Value, recurse_times: usize) -> JsString {
        let Some(address) = value.address() else {
            return self.format_primitive(value);
        };
        // `formatRaw` of a `Date` without own properties: `toISOString()`, or
        // `Invalid Date`, at any depth.
        if let Some(time) = value.date_value() {
            return JsString::from(super::date::inspect(time).as_str());
        }
        // `Buffer.prototype[inspect.custom]` and a class, at any depth.
        if let Value::Object(object) = value
            && let Some(text) = super::node::inspected(&object.borrow())
        {
            return JsString::from(text.as_str());
        }
        if let Some(thrown) = caught(value) {
            return self.format_error(&thrown, address, recurse_times);
        }
        if self.seen.contains(&address) {
            let index = match self.circular.iter().position(|&a| a == address) {
                Some(index) => index + 1,
                None => {
                    self.circular.push(address);
                    self.circular.len()
                }
            };
            return JsString::from(format!("[Circular *{index}]").as_str());
        }
        self.format_raw(value, address, recurse_times)
    }

    fn format_primitive(&self, value: &Value) -> JsString {
        match value {
            Value::String(text) => {
                let (text, trailer) = if text.len() > MAX_STRING_LENGTH {
                    let remaining = text.len() - MAX_STRING_LENGTH;
                    (
                        JsString::from_units(text.units()[..MAX_STRING_LENGTH].to_vec()),
                        format!(
                            "... {remaining} more character{}",
                            if remaining > 1 { "s" } else { "" }
                        ),
                    )
                } else {
                    (text.clone(), String::new())
                };
                let mut out = JsString::new();
                if text.len() > MIN_LINE_LENGTH
                    && (text.len() + self.indentation + 4) > self.break_length
                {
                    // Split after each `\n`, one quoted piece per line.
                    let separator = format!(" +\n{}", " ".repeat(self.indentation + 2));
                    let units = text.units();
                    let mut start = 0;
                    for (i, &unit) in units.iter().enumerate() {
                        if unit == u16::from(b'\n') && i + 1 < units.len() {
                            out.push_js(&str_escape(&units[start..=i]));
                            out.push_str(&separator);
                            start = i + 1;
                        }
                    }
                    out.push_js(&str_escape(&units[start..]));
                } else {
                    out = str_escape(text.units());
                }
                out.push_str(&trailer);
                out
            }
            Value::Number(n) => format_number(*n),
            Value::Bool(b) => JsString::from(if *b { "true" } else { "false" }),
            Value::Undefined => JsString::from("undefined"),
            Value::Null => JsString::from("null"),
            _ => unreachable!("objects have an address"),
        }
    }

    fn format_raw(&mut self, value: &Value, address: usize, recurse_times: usize) -> JsString {
        let mut braces = ("{".to_owned(), "}");
        let mut extras = Extras::Object;
        let constructor_name: String;
        let mut keys: Vec<(JsString, Value, bool)> = Vec::new();
        let mut slot = Slot::None;
        // `getFunctionBase()`
        let mut function = None;
        match value {
            Value::Array(items) => {
                if self.show_hidden {
                    let length = Value::Number(items.borrow().len() as f64);
                    keys.push((JsString::from("length"), length, false));
                }
                if items.borrow().is_empty() && keys.is_empty() {
                    return JsString::from("[]");
                }
                braces = ("[".to_owned(), "]");
                extras = Extras::Array;
                constructor_name = "Array".to_owned();
            }
            Value::Object(object) => {
                let object = object.borrow();
                keys = object
                    .entries()
                    .map(|(k, v)| (k.clone(), v.clone(), true))
                    .collect();
                if let Some(table) = object.collection() {
                    // `formatMap` / `formatSet`: `Map(2) { 'a' => 1, ... }`.
                    let name = if object.is_set() { "Set" } else { "Map" };
                    if table.is_empty() && keys.is_empty() {
                        return JsString::from(format!("{name}(0) {{}}").as_str());
                    }
                    braces.0 = format!("{name}({}) {{", table.len());
                    constructor_name = name.to_owned();
                    slot = if object.is_set() {
                        Slot::Set(table.entries().map(|(k, _)| k.clone()).collect())
                    } else {
                        Slot::Map(table.entries().cloned().collect())
                    };
                } else if let Some(cursor) = object.cursor() {
                    // `formatIterator`: what is still ahead, without taking it.
                    let what = if cursor.of_set() { "Set" } else { "Map" };
                    let tag = if cursor.yields_entries() {
                        "Entries"
                    } else {
                        "Iterator"
                    };
                    braces.0 = format!("[{what} {tag}] {{");
                    constructor_name = format!("Object [{what} Iterator]");
                    slot = Slot::Iterator {
                        pairs: cursor.yields_entries(),
                        items: cursor.remaining(),
                    };
                } else if let Some(text) = object.function().and_then(|f| f.text()) {
                    if keys.is_empty() {
                        return JsString::from(text);
                    }
                    constructor_name = "Function".to_owned();
                    function = Some(text);
                } else if let Some(name) = object.null_prototype_name() {
                    braces.0 = format!("{name} {{");
                    constructor_name = name.to_owned();
                } else if let Some(name) = object.class_name() {
                    braces.0 = format!("{name} {{");
                    constructor_name = name.to_owned();
                } else {
                    constructor_name = "Object".to_owned();
                }
                if keys.is_empty() && matches!(slot, Slot::None) {
                    return JsString::from(format!("{}}}", braces.0).as_str());
                }
            }
            Value::Promise(_) => {
                braces.0 = "Promise {".to_owned();
                constructor_name = "Promise".to_owned();
            }
            // Never printed by a translated program (the frontend keeps Observables in
            // interceptors' return values).
            Value::Observable(_) => return JsString::from("Observable {}"),
            _ => unreachable!("only objects have an address"),
        }
        if recurse_times > self.depth {
            return JsString::from(
                if constructor_name.starts_with('[') {
                    constructor_name.to_owned()
                } else {
                    format!("[{constructor_name}]")
                }
                .as_str(),
            );
        }
        let recurse_times = recurse_times + 1;
        self.seen.push(address);
        self.current_depth = recurse_times;
        let mut output: Vec<JsString> = match value {
            Value::Array(items) => {
                let items: Vec<Value> = items.borrow().clone();
                let shown = items.len().min(MAX_ARRAY_LENGTH);
                let mut output: Vec<JsString> = items[..shown]
                    .iter()
                    .map(|item| self.property_value(item, recurse_times))
                    .collect();
                let remaining = items.len() - shown;
                if remaining > 0 {
                    output.push(JsString::from(
                        format!(
                            "... {remaining} more item{}",
                            if remaining > 1 { "s" } else { "" }
                        )
                        .as_str(),
                    ));
                }
                output
            }
            Value::Promise(promise) => vec![self.promise(promise, recurse_times)],
            _ => self.slot_entries(slot, recurse_times),
        };
        for (key, item, enumerable) in &keys {
            let mut entry = if !enumerable {
                JsString::from(format!("[{key}]").as_str())
            } else if key.eq_str("__proto__") {
                JsString::from("['__proto__']")
            } else if is_identifier(key) {
                key.clone()
            } else {
                str_escape(key.units())
            };
            entry.push_str(": ");
            entry.push_js(&self.property_value(item, recurse_times));
            output.push(entry);
        }
        let mut base = JsString::from(function.unwrap_or_default());
        if let Some(index) = self.circular.iter().position(|&a| a == address) {
            let separator = if function.is_some() { " " } else { "" };
            base = JsString::from(
                format!(
                    "<ref *{}>{separator}{}",
                    index + 1,
                    function.unwrap_or_default()
                )
                .as_str(),
            );
        }
        self.seen.pop();
        let items = match value {
            Value::Array(items) => items.borrow().clone(),
            _ => Vec::new(),
        };
        self.reduce_to_single_string(output, &base, &braces, extras, recurse_times, &items)
    }

    /// `formatError` and the rest of `formatRaw` for an error: what [`Thrown::printed`]
    /// gives, the stack (without V8's frames) as the base, then its properties. Node's
    /// base always has its frames, so more than one line: the properties never go on
    /// the base's line.
    fn format_error(&mut self, thrown: &Thrown, address: usize, recurse_times: usize) -> JsString {
        let Some(Printed { header, entries }) = thrown.printed() else {
            // `printable()` and `log::call()` refuse these first.
            return JsString::from(not_printed(thrown).as_str());
        };
        let base = JsString::from(header.as_str());
        if entries.is_empty() {
            return base;
        }
        let recurse_times = recurse_times + 1;
        self.seen.push(address);
        self.current_depth = recurse_times;
        let output: Vec<JsString> = entries
            .iter()
            .map(|(key, shown)| {
                let mut entry = JsString::from(*key);
                entry.push_str(": ");
                match shown {
                    Shown::Value(value) => {
                        entry.push_js(&self.property_value(value, recurse_times))
                    }
                    Shown::Inspected(text) => entry.push_str(text),
                }
                entry
            })
            .collect();
        self.seen.pop();
        let indentation = format!("\n{}", " ".repeat(self.indentation));
        let mut out = base;
        out.push_str(" {");
        out.push_str(&indentation);
        out.push_str("  ");
        out.push_js(&join(&output, &format!(",{indentation}  ")));
        out.push_str(&indentation);
        out.push_str("}");
        out
    }

    /// `formatProperty`'s value part: indented two more.
    /// The entries `formatMap`, `formatSet` and `formatIterator` print, at most
    /// `maxArrayLength` of them.
    fn slot_entries(&mut self, slot: Slot, recurse_times: usize) -> Vec<JsString> {
        let more = |remaining: usize| {
            JsString::from(
                format!(
                    "... {remaining} more item{}",
                    if remaining > 1 { "s" } else { "" }
                )
                .as_str(),
            )
        };
        let mut output = Vec::new();
        self.indentation += 2;
        let total = match slot {
            Slot::None => 0,
            Slot::Map(entries) => {
                for (key, value) in entries.iter().take(MAX_ARRAY_LENGTH) {
                    let mut entry = self.format_value(key, recurse_times);
                    entry.push_str(" => ");
                    entry.push_js(&self.format_value(value, recurse_times));
                    output.push(entry);
                }
                entries.len()
            }
            Slot::Set(values)
            | Slot::Iterator {
                pairs: false,
                items: values,
            } => {
                for value in values.iter().take(MAX_ARRAY_LENGTH) {
                    output.push(self.format_value(value, recurse_times));
                }
                values.len()
            }
            Slot::Iterator { pairs: true, items } => {
                for pair in items.chunks(2).take(MAX_ARRAY_LENGTH) {
                    let shown = pair
                        .iter()
                        .map(|item| self.format_value(item, recurse_times))
                        .collect();
                    let braces = ("[".to_owned(), "]");
                    output.push(self.reduce_to_single_string(
                        shown,
                        &JsString::new(),
                        &braces,
                        Extras::Array,
                        recurse_times,
                        pair,
                    ));
                }
                items.len() / 2
            }
        };
        self.indentation -= 2;
        if total > MAX_ARRAY_LENGTH {
            output.push(more(total - MAX_ARRAY_LENGTH));
        }
        output
    }

    fn property_value(&mut self, value: &Value, recurse_times: usize) -> JsString {
        self.indentation += 2;
        let out = self.format_value(value, recurse_times);
        self.indentation -= 2;
        out
    }

    fn promise(&mut self, promise: &Promise, recurse_times: usize) -> JsString {
        match promise.result() {
            None => JsString::from("<pending>"),
            Some(Ok(value)) => self.property_value(&value, recurse_times),
            Some(Err(thrown)) => {
                let (_, body) = thrown.reply();
                let mut out = JsString::from("<rejected> ");
                out.push_js(&self.property_value(&body, recurse_times));
                out
            }
        }
    }

    fn reduce_to_single_string(
        &self,
        mut output: Vec<JsString>,
        base: &JsString,
        braces: &(String, &str),
        extras: Extras,
        recurse_times: usize,
        items: &[Value],
    ) -> JsString {
        let entries = output.len();
        let prefix = |out: &mut JsString| {
            if !base.is_empty() {
                out.push_js(base);
                out.push_str(" ");
            }
        };
        // `compact: false` always breaks the lines.
        if let Some(compact) = self.compact {
            if extras == Extras::Array && entries > 6 {
                output = self.group_array_elements(output, items);
            }
            if self.current_depth - recurse_times < compact && entries == output.len() {
                let start =
                    output.len() + self.indentation + utf16_len(&braces.0) + base.len() + 10;
                if is_below_break_length(&output, start, base, self.break_length) {
                    let joined = join(&output, ", ");
                    if !joined.units().contains(&u16::from(b'\n')) {
                        let mut out = JsString::new();
                        prefix(&mut out);
                        out.push_str(&braces.0);
                        out.push_str(" ");
                        out.push_js(&joined);
                        out.push_str(" ");
                        out.push_str(braces.1);
                        return out;
                    }
                }
            }
        }
        let indentation = format!("\n{}", " ".repeat(self.indentation));
        let mut out = JsString::new();
        prefix(&mut out);
        out.push_str(&braces.0);
        out.push_str(&indentation);
        out.push_str("  ");
        out.push_js(&join(&output, &format!(",{indentation}  ")));
        out.push_str(&indentation);
        out.push_str(braces.1);
        out
    }

    fn group_array_elements(&self, output: Vec<JsString>, items: &[Value]) -> Vec<JsString> {
        let mut total_length = 0;
        let mut max_length = 0;
        let mut output_length = output.len();
        if MAX_ARRAY_LENGTH < output.len() {
            // The "... n more items" entry does not count.
            output_length -= 1;
        }
        const SEPARATOR_SPACE: usize = 2;
        let data_len: Vec<usize> = output[..output_length].iter().map(string_width).collect();
        for &len in &data_len {
            total_length += len + SEPARATOR_SPACE;
            max_length = max_length.max(len);
        }
        let actual_max = max_length + SEPARATOR_SPACE;
        let compact = self.compact.unwrap_or(COMPACT);
        if actual_max * 3 + self.indentation < self.break_length
            && (total_length as f64 / actual_max as f64 > 5.0 || max_length <= 6)
        {
            let average_bias =
                (actual_max as f64 - total_length as f64 / output.len() as f64).sqrt();
            let biased_max = (actual_max as f64 - 3.0 - average_bias).max(1.0);
            let columns = [
                js_round((2.5 * biased_max * output_length as f64).sqrt() / biased_max),
                (self.break_length.saturating_sub(self.indentation) as f64 / actual_max as f64)
                    .floor(),
                (compact * 4) as f64,
                15.0,
            ]
            .into_iter()
            .fold(f64::INFINITY, f64::min);
            if columns <= 1.0 {
                return output;
            }
            let columns = columns as usize;
            let mut max_line_length = Vec::with_capacity(columns);
            for i in 0..columns {
                let mut line_max = 0;
                let mut j = i;
                while j < output.len() {
                    // `dataLen[j]` is undefined past `outputLength`: never larger.
                    if let Some(&len) = data_len.get(j) {
                        line_max = line_max.max(len);
                    }
                    j += columns;
                }
                max_line_length.push(line_max + SEPARATOR_SPACE);
            }
            let pad_start =
                (0..output.len()).all(|i| matches!(items.get(i), Some(Value::Number(_))));
            let mut grouped = Vec::new();
            let mut i = 0;
            while i < output_length {
                let max = (i + columns).min(output_length);
                let mut line = JsString::new();
                let mut j = i;
                while j < max - 1 {
                    let mut cell = output[j].clone();
                    cell.push_str(", ");
                    let padding = max_line_length[j - i] + output[j].len() - data_len[j];
                    line.push_js(&pad(cell, padding, pad_start));
                    j += 1;
                }
                if pad_start {
                    let padding =
                        max_line_length[j - i] + output[j].len() - data_len[j] - SEPARATOR_SPACE;
                    line.push_js(&pad(output[j].clone(), padding, true));
                } else {
                    line.push_js(&output[j]);
                }
                grouped.push(line);
                i += columns;
            }
            if MAX_ARRAY_LENGTH < output.len() {
                grouped.push(output[output_length].clone());
            }
            return grouped;
        }
        output
    }
}

/// `Math.round`: halves round up.
fn js_round(x: f64) -> f64 {
    (x + 0.5).floor()
}

fn pad(text: JsString, width: usize, start: bool) -> JsString {
    if text.len() >= width {
        return text;
    }
    let spaces = JsString::from(" ".repeat(width - text.len()).as_str());
    let mut out = JsString::new();
    if start {
        out.push_js(&spaces);
        out.push_js(&text);
    } else {
        out.push_js(&text);
        out.push_js(&spaces);
    }
    out
}

fn utf16_len(text: &str) -> usize {
    text.encode_utf16().count()
}

fn join(parts: &[JsString], separator: &str) -> JsString {
    let mut out = JsString::new();
    for (i, part) in parts.iter().enumerate() {
        if i > 0 {
            out.push_str(separator);
        }
        out.push_js(part);
    }
    out
}

fn is_below_break_length(
    output: &[JsString],
    start: usize,
    base: &JsString,
    break_length: usize,
) -> bool {
    let mut total = output.len() + start;
    if total + output.len() > break_length {
        return false;
    }
    for entry in output {
        total += entry.len();
        if total > break_length {
            return false;
        }
    }
    !base.units().contains(&u16::from(b'\n'))
}

/// `/^[a-zA-Z_][a-zA-Z_0-9]*$/`: a key printed without quotes.
fn is_identifier(key: &JsString) -> bool {
    let units = key.units();
    let ascii = |u: u16, digits: bool| {
        u8::try_from(u)
            .is_ok_and(|b| b.is_ascii_alphabetic() || b == b'_' || (digits && b.is_ascii_digit()))
    };
    !units.is_empty() && ascii(units[0], false) && units[1..].iter().all(|&u| ascii(u, true))
}

/// The columns `text` takes in a terminal (`getStringWidth` without ICU).
fn string_width(text: &JsString) -> usize {
    char::decode_utf16(text.units().iter().copied())
        .map(|c| {
            let code = c.map_or(0xFFFD, u32::from);
            if is_full_width(code) {
                2
            } else if is_zero_width(code) {
                0
            } else {
                1
            }
        })
        .sum()
}

fn is_zero_width(code: u32) -> bool {
    code <= 0x1F
        || (0x7F..=0x9F).contains(&code)
        || (0x300..=0x36F).contains(&code)
        || (0x200B..=0x200F).contains(&code)
        || (0x20D0..=0x20FF).contains(&code)
        || (0xFE00..=0xFE0F).contains(&code)
        || (0xFE20..=0xFE2F).contains(&code)
        || (0xE0100..=0xE01EF).contains(&code)
}

fn is_full_width(code: u32) -> bool {
    code >= 0x1100
        && (code <= 0x115F
            || code == 0x2329
            || code == 0x232A
            || ((0x2E80..=0x3247).contains(&code) && code != 0x303F)
            || (0x3250..=0x4DBF).contains(&code)
            || (0x4E00..=0xA4C6).contains(&code)
            || (0xA960..=0xA97C).contains(&code)
            || (0xAC00..=0xD7A3).contains(&code)
            || (0xF900..=0xFAFF).contains(&code)
            || (0xFE10..=0xFE19).contains(&code)
            || (0xFE30..=0xFE6B).contains(&code)
            || (0xFF01..=0xFF60).contains(&code)
            || (0xFFE0..=0xFFE6).contains(&code)
            || (0x1B000..=0x1B001).contains(&code)
            || (0x1F200..=0x1F251).contains(&code)
            || (0x1F300..=0x1F64F).contains(&code)
            || (0x20000..=0x3FFFD).contains(&code)
            || is_wide_emoji(code))
}

/// Emoji that ICU's East Asian Width calls wide (Node has ICU, so it counts them as 2).
fn is_wide_emoji(code: u32) -> bool {
    const RANGES: [(u32, u32); 40] = [
        (0x231A, 0x231B),
        (0x23E9, 0x23EC),
        (0x23F0, 0x23F0),
        (0x23F3, 0x23F3),
        (0x25FD, 0x25FE),
        (0x2614, 0x2615),
        (0x2648, 0x2653),
        (0x267F, 0x267F),
        (0x2693, 0x2693),
        (0x26A1, 0x26A1),
        (0x26AA, 0x26AB),
        (0x26BD, 0x26BE),
        (0x26C4, 0x26C5),
        (0x26CE, 0x26CE),
        (0x26D4, 0x26D4),
        (0x26EA, 0x26EA),
        (0x26F2, 0x26F3),
        (0x26F5, 0x26F5),
        (0x26FA, 0x26FA),
        (0x26FD, 0x26FD),
        (0x2705, 0x2705),
        (0x270A, 0x270B),
        (0x2728, 0x2728),
        (0x274C, 0x274C),
        (0x274E, 0x274E),
        (0x2753, 0x2755),
        (0x2757, 0x2757),
        (0x2795, 0x2797),
        (0x27B0, 0x27B0),
        (0x27BF, 0x27BF),
        (0x2B1B, 0x2B1C),
        (0x2B50, 0x2B50),
        (0x2B55, 0x2B55),
        (0x1F004, 0x1F004),
        (0x1F0CF, 0x1F0CF),
        (0x1F18E, 0x1F18E),
        (0x1F191, 0x1F19A),
        (0x1F680, 0x1F6FF),
        (0x1F900, 0x1F9FF),
        (0x1FA70, 0x1FAFF),
    ];
    RANGES
        .iter()
        .any(|&(low, high)| (low..=high).contains(&code))
}

/// `strEscape`: a quoted string literal. Single quotes, unless the text has a single
/// quote and no double quote (then double quotes), or has both but no backtick and no
/// `${` (then backticks).
fn str_escape(units: &[u16]) -> JsString {
    let has = |c: u8| units.contains(&u16::from(c));
    let quote = if !has(b'\'') {
        b'\''
    } else if !has(b'"') {
        b'"'
    } else if !has(b'`') && !units.windows(2).any(|w| w == [0x24, 0x7B]) {
        b'`'
    } else {
        b'\''
    };
    let mut out = JsString::new();
    out.push_unit(u16::from(quote));
    let mut i = 0;
    while i < units.len() {
        let unit = units[i];
        let escaped = match unit {
            0x08 => Some("\\b".to_owned()),
            0x09 => Some("\\t".to_owned()),
            0x0A => Some("\\n".to_owned()),
            0x0C => Some("\\f".to_owned()),
            0x0D => Some("\\r".to_owned()),
            0x00..=0x1F | 0x7F..=0x9F => Some(format!("\\x{unit:02X}")),
            0x5C => Some("\\\\".to_owned()),
            0x27 if quote == b'\'' => Some("\\'".to_owned()),
            0xD800..=0xDBFF
                if units
                    .get(i + 1)
                    .is_some_and(|n| (0xDC00..=0xDFFF).contains(n)) =>
            {
                out.push_unit(unit);
                out.push_unit(units[i + 1]);
                i += 2;
                continue;
            }
            0xD800..=0xDFFF => Some(format!("\\u{unit:x}")),
            _ => None,
        };
        match escaped {
            Some(text) => out.push_str(&text),
            None => out.push_unit(unit),
        }
        i += 1;
    }
    out.push_unit(u16::from(quote));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn f(args: &[Value]) -> String {
        format(args).unwrap().to_string_lossy()
    }

    #[test]
    fn formats_like_node() {
        let object = Value::object(vec![
            ("id", Value::Number(1.0)),
            ("name", Value::str("Tom")),
            ("tags", Value::array(vec![Value::str("a")])),
        ]);
        assert_eq!(
            f(std::slice::from_ref(&object)),
            "{ id: 1, name: 'Tom', tags: [ 'a' ] }"
        );
        assert_eq!(
            f(&[Value::str("cat"), object]),
            "cat { id: 1, name: 'Tom', tags: [ 'a' ] }"
        );
        assert_eq!(
            f(&[Value::str("%s is %d"), Value::str("x"), Value::str("4")]),
            "x is 4"
        );
        assert_eq!(
            f(&[Value::Number(-0.0), Value::Null, Value::Undefined]),
            "-0 null undefined"
        );
        assert_eq!(f(&[Value::array(vec![]), Value::object(vec![])]), "[] {}");
        assert_eq!(f(&[Value::array(vec![Value::str("it's")])]), "[ \"it's\" ]");
    }
}
