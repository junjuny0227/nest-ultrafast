//! `JSON.stringify` and `JSON.parse` with V8's exact output and error messages.

use std::collections::HashSet;

use super::{JsString, Object, TypeError, Value, function::is_function, number};

/// `JSON.stringify(value)`; `Ok(None)` is `undefined` (nothing to serialize). A value
/// that contains itself is V8's `TypeError` (only its first line: the rest names the
/// path, which only ever reaches a log).
///
/// Nothing recurses, as in V8's own fast path (Node 26): a request decides how deep a
/// value nests, and an answer that echoes it must not end the process.
///
/// A function, or a class as a value, is `undefined` in JSON. Alone it is refused:
/// what then sends or stores nothing differs from caller to caller
/// ([`super::json_stringify`] is `JSON.stringify()` itself).
pub fn stringify(value: &Value) -> Result<Option<JsString>, TypeError> {
    if is_function(value) {
        return Err(TypeError::refusal(&crate::exception::Thrown::unsupported(
            "a function or a class where JSON is sent".to_owned(),
        )));
    }
    let mut out = JsString::new();
    let mut open = Nesting::default();
    let mut ancestors = Ancestors::default();
    if !write(value, &mut out, &mut open, &mut ancestors)? {
        return Ok(None);
    }
    while let Some(parent) = open.last_mut() {
        let Some(child) = parent.write_leaves(&mut out) else {
            ancestors.pop();
            open.pop();
            continue;
        };
        let in_array = matches!(parent.value, Value::Array(_));
        if !write(&child, &mut out, &mut open, &mut ancestors)? && in_array {
            out.push_str("null");
        }
    }
    Ok(Some(out))
}

/// A stack with an entry for each level a value nests, in blocks: one buffer for a deep
/// value is several MB, which allocators keep for the process when it is freed (macOS
/// kept 460 MB of them).
struct Nesting<T> {
    /// The blocks below `top`, each full.
    below: Vec<Vec<T>>,
    /// Empty only when the stack is.
    top: Vec<T>,
}

impl<T> Default for Nesting<T> {
    fn default() -> Self {
        Nesting {
            below: Vec::new(),
            top: Vec::new(),
        }
    }
}

impl<T> Nesting<T> {
    const BLOCK: usize = 128;

    fn push(&mut self, entry: T) {
        if self.top.len() == Self::BLOCK {
            let block = Vec::with_capacity(Self::BLOCK);
            self.below.push(std::mem::replace(&mut self.top, block));
        }
        self.top.push(entry);
    }

    fn pop(&mut self) -> Option<T> {
        let entry = self.top.pop();
        if self.top.is_empty()
            && let Some(block) = self.below.pop()
        {
            self.top = block;
        }
        entry
    }

    fn last_mut(&mut self) -> Option<&mut T> {
        self.top.last_mut()
    }
}

/// The arrays and objects around the one being written, by address.
#[derive(Default)]
pub(crate) struct Ancestors {
    path: Vec<usize>,
    /// The same, once there are more than a look through `path` is quick for.
    set: HashSet<usize>,
}

impl Ancestors {
    const FEW: usize = 32;

    pub(crate) fn contains(&self, address: usize) -> bool {
        if self.path.len() <= Self::FEW {
            self.path.contains(&address)
        } else {
            self.set.contains(&address)
        }
    }

    pub(crate) fn len(&self) -> usize {
        self.path.len()
    }

    pub(crate) fn push(&mut self, address: usize) {
        self.path.push(address);
        if self.path.len() == Self::FEW + 1 {
            self.set = self.path.iter().copied().collect();
        } else if self.path.len() > Self::FEW {
            self.set.insert(address);
        }
    }

    pub(crate) fn pop(&mut self) {
        if let Some(address) = self.path.pop()
            && self.path.len() > Self::FEW
        {
            self.set.remove(&address);
        }
    }
}

/// An array or object whose `[` or `{` is written.
struct Open {
    value: Value,
    /// Its next item or property.
    next: usize,
    /// Whether a property is written (an object leaves out the `undefined` ones).
    any: bool,
}

impl Open {
    /// Writes on up to the next array or object in it, which is returned; `None` when it
    /// is written whole, its bracket too.
    fn write_leaves(&mut self, out: &mut JsString) -> Option<Value> {
        match &self.value {
            Value::Array(items) => {
                let items = items.borrow();
                while let Some(item) = items.get(self.next) {
                    if self.next > 0 {
                        out.push_str(",");
                    }
                    self.next += 1;
                    if item.address().is_some() {
                        return Some(item.clone());
                    }
                    if !write_leaf(item, out) {
                        out.push_str("null");
                    }
                }
                out.push_str("]");
            }
            Value::Object(this) => {
                let object = this.borrow();
                for (key, item) in object.entries_from(self.next) {
                    self.next += 1;
                    // (An object in itself is borrowed already.)
                    let itself =
                        matches!(item, Value::Object(item) if std::sync::Arc::ptr_eq(item, this));
                    if matches!(item, Value::Undefined) || !itself && is_function(item) {
                        continue;
                    }
                    if self.any {
                        out.push_str(",");
                    }
                    self.any = true;
                    quote(key, out);
                    out.push_str(":");
                    if item.address().is_some() {
                        return Some(item.clone());
                    }
                    write_leaf(item, out);
                }
                out.push_str("}");
            }
            _ => {}
        }
        None
    }
}

/// Writes a primitive value; false for `undefined`, which is nothing in JSON.
fn write_leaf(value: &Value, out: &mut JsString) -> bool {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Number(n) if n.is_finite() => out.push_str(&number::to_string(*n)),
        Value::Number(_) => out.push_str("null"),
        Value::String(s) => quote(s, out),
        _ => return false,
    }
    true
}

/// Writes `value`, of an array or object only the opening bracket: it is then the last of
/// `open`. False for `undefined`.
fn write(
    value: &Value,
    out: &mut JsString,
    open: &mut Nesting<Open>,
    ancestors: &mut Ancestors,
) -> Result<bool, TypeError> {
    let Some(address) = value.address() else {
        return Ok(write_leaf(value, out));
    };
    // (What `toJSON()` replaces is never an ancestor.)
    if ancestors.contains(address) {
        return Err(TypeError(
            "Converting circular structure to JSON".to_owned(),
        ));
    }
    if matches!(value, Value::Object(object) if object.borrow().has_class())
        && let Some(written) = write_instance(value, out, open, ancestors)?
    {
        return Ok(written);
    }
    match value {
        Value::Array(_) => out.push_str("["),
        Value::Object(_) => out.push_str("{"),
        // No own enumerable properties.
        _ => {
            out.push_str("{}");
            return Ok(true);
        }
    }
    ancestors.push(address);
    open.push(Open {
        value: value.clone(),
        next: 0,
        any: false,
    });
    Ok(true)
}

/// What an instance has instead of properties (`toJSON()`); `None`: write its properties.
fn write_instance(
    value: &Value,
    out: &mut JsString,
    open: &mut Nesting<Open>,
    ancestors: &mut Ancestors,
) -> Result<Option<bool>, TypeError> {
    // `toJSON()` of a `Date`: `toISOString()`, `null` for an invalid date.
    if let Some(time) = value.date_value() {
        if time.is_finite() {
            quote(&JsString::from(super::date::iso_string(time).as_str()), out);
        } else {
            out.push_str("null");
        }
        return Ok(Some(true));
    }
    // `toJSON()` of a `Buffer` (`{ type, data }`) or a `URL` (its href).
    if let Value::Object(object) = value {
        let json = {
            let object = object.borrow();
            if let Some(fields) = object.thrown().and_then(|thrown| thrown.fields().cloned()) {
                // Its own enumerable properties (an error has no `toJSON()`).
                Some(Ok(fields))
            } else if object.thrown().is_some() {
                Some(Err(crate::exception::Thrown::unsupported(
                    "a caught error in JSON".to_owned(),
                )))
            } else if object.injected_instance().is_some() {
                // Node writes the fields of the class instance (a TypeORM query builder:
                // a circular structure), which the runtime does not hold.
                Some(Err(crate::exception::Thrown::unsupported(
                    "an object nest-ultrafast holds by reference (an injected instance, a TypeORM query builder) in JSON".to_owned(),
                )))
            } else {
                super::node::to_json(&object)
            }
        };
        match json {
            // A plain object, a string or `null`: written as it is.
            Some(Ok(json)) => return write(&json, out, open, ancestors).map(Some),
            Some(Err(refused)) => return Err(TypeError::refusal(&refused)),
            None => {}
        }
    }
    Ok(None)
}

/// `QuoteJSONString` (well-formed `JSON.stringify`: lone surrogates are escaped).
pub(crate) fn quote(s: &JsString, out: &mut JsString) {
    out.push_str("\"");
    let units = s.units();
    let mut i = 0;
    while i < units.len() {
        let unit = units[i];
        match unit {
            0x22 => out.push_str("\\\""),
            0x5C => out.push_str("\\\\"),
            0x08 => out.push_str("\\b"),
            0x0C => out.push_str("\\f"),
            0x0A => out.push_str("\\n"),
            0x0D => out.push_str("\\r"),
            0x09 => out.push_str("\\t"),
            0x00..=0x1F => out.push_str(&format!("\\u{unit:04x}")),
            0xD800..=0xDBFF if matches!(units.get(i + 1), Some(0xDC00..=0xDFFF)) => {
                out.push_unit(unit);
                out.push_unit(units[i + 1]);
                i += 1;
            }
            0xD800..=0xDFFF => out.push_str(&format!("\\u{unit:04x}")),
            _ => out.push_unit(unit),
        }
        i += 1;
    }
    out.push_str("\"");
}

/// `JSON.parse(text)`; the error is V8's `SyntaxError` message.
pub fn parse(text: &JsString) -> Result<Value, JsString> {
    let mut parser = Parser {
        src: text.units(),
        pos: 0,
    };
    parser.skip_whitespace();
    let value = parser.value()?;
    parser.skip_whitespace();
    if parser.pos < parser.src.len() {
        return Err(parser.error_at(Message::NonWhitespaceAfterJson));
    }
    Ok(value)
}

/// An array or object read in part, an object with the key its next value is for.
enum Partial {
    Array(Vec<Value>),
    Object(Object, JsString),
}

struct Parser<'a> {
    src: &'a [u16],
    pos: usize,
}

/// V8's `JsonToken` classes for the character at an error position.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Token {
    Eos,
    Number,
    String,
    Other,
}

/// V8 message templates that carry a position.
#[derive(Clone, Copy)]
enum Message {
    ExpectedPropNameOrRBrace,
    ExpectedDoubleQuotedPropertyName,
    ExpectedColonAfterPropertyName,
    ExpectedCommaOrRBrace,
    ExpectedCommaOrRBrack,
    UnterminatedString,
    BadControlCharacter,
    BadEscapedCharacter,
    BadUnicodeEscape,
    NoNumberAfterMinusSign,
    UnterminatedFractionalNumber,
    ExponentPartMissingNumber,
    NonWhitespaceAfterJson,
    UnexpectedNumber,
    UnexpectedString,
}

impl Message {
    fn text(self) -> &'static str {
        match self {
            Message::ExpectedPropNameOrRBrace => "Expected property name or '}' in JSON",
            Message::ExpectedDoubleQuotedPropertyName => {
                "Expected double-quoted property name in JSON"
            }
            Message::ExpectedColonAfterPropertyName => "Expected ':' after property name in JSON",
            Message::ExpectedCommaOrRBrace => "Expected ',' or '}' after property value in JSON",
            Message::ExpectedCommaOrRBrack => "Expected ',' or ']' after array element in JSON",
            Message::UnterminatedString => "Unterminated string in JSON",
            Message::BadControlCharacter => "Bad control character in string literal in JSON",
            Message::BadEscapedCharacter => "Bad escaped character in JSON",
            Message::BadUnicodeEscape => "Bad Unicode escape in JSON",
            Message::NoNumberAfterMinusSign => "No number after minus sign in JSON",
            Message::UnterminatedFractionalNumber => "Unterminated fractional number in JSON",
            Message::ExponentPartMissingNumber => "Exponent part is missing a number in JSON",
            Message::NonWhitespaceAfterJson => "Unexpected non-whitespace character after JSON",
            Message::UnexpectedNumber => "Unexpected number in JSON",
            Message::UnexpectedString => "Unexpected string in JSON",
        }
    }
}

const fn unit(c: char) -> u16 {
    c as u16
}

impl Parser<'_> {
    fn peek(&self) -> Option<u16> {
        self.src.get(self.pos).copied()
    }

    fn skip_whitespace(&mut self) {
        while matches!(self.peek(), Some(0x20 | 0x09 | 0x0A | 0x0D)) {
            self.pos += 1;
        }
    }

    fn token_at(&self, pos: usize) -> Token {
        match self.src.get(pos) {
            None => Token::Eos,
            Some(&c) if c == unit('"') => Token::String,
            Some(&c) if c == unit('-') || (unit('0')..=unit('9')).contains(&c) => Token::Number,
            Some(_) => Token::Other,
        }
    }

    /// `"<message> at position N (line L column C)"`
    fn error_at(&self, message: Message) -> JsString {
        let (line, column) = self.line_and_column();
        JsString::from(format!(
            "{} at position {} (line {line} column {column})",
            message.text(),
            self.pos
        ))
    }

    /// V8's `CalculateFileLocation`: `\r\n`, `\r` and `\n` each end a line.
    fn line_and_column(&self) -> (usize, usize) {
        let mut line = 1;
        let mut line_start = 0;
        let mut i = 0;
        while i < self.pos {
            let c = self.src[i];
            if c == 0x0D && i + 1 < self.pos && self.src[i + 1] == 0x0A {
                i += 1;
            }
            if self.src[i] == 0x0D || self.src[i] == 0x0A {
                line += 1;
                line_start = i + 1;
            }
            i += 1;
        }
        (line, 1 + i - line_start)
    }

    /// V8's `ReportUnexpectedToken` without an explicit message.
    fn unexpected(&self) -> JsString {
        match self.token_at(self.pos) {
            Token::Eos => JsString::from("Unexpected end of JSON input"),
            Token::Number => self.error_at(Message::UnexpectedNumber),
            Token::String => self.error_at(Message::UnexpectedString),
            Token::Other => self.unexpected_token(),
        }
    }

    fn unexpected_token(&self) -> JsString {
        const SPECIAL: [&str; 4] = ["undefined", "NaN", "Infinity", "[object Object]"];
        let source = JsString::from_units(self.src.to_vec());
        if SPECIAL.iter().any(|s| source.eq_str(s)) {
            let mut out = JsString::from("\"");
            out.push_js(&source);
            out.push_str("\" is not valid JSON");
            return out;
        }
        const CONTEXT: usize = 10;
        let length = self.src.len();
        let pos = self.pos;
        let (start, end, before, after) = if length < CONTEXT * 2 + 1 {
            (0, length, "", "")
        } else if pos < CONTEXT {
            (0, pos + CONTEXT, "", "...")
        } else if pos < length - CONTEXT {
            (pos - CONTEXT, pos + CONTEXT, "...", "...")
        } else {
            (pos - CONTEXT, length, "...", "")
        };
        let mut out = JsString::from("Unexpected token '");
        out.push_unit(self.src[pos]);
        out.push_str("', ");
        out.push_str(before);
        out.push_str("\"");
        out.push_js(&JsString::from_units(self.src[start..end].to_vec()));
        out.push_str("\"");
        out.push_str(after);
        out.push_str(" is not valid JSON");
        out
    }

    /// One value, without recursion: a request decides how deep it nests, and V8 reads any
    /// depth.
    fn value(&mut self) -> Result<Value, JsString> {
        let mut open: Nesting<Partial> = Nesting::default();
        loop {
            let Some(c) = self.peek() else {
                return Err(self.unexpected());
            };
            let mut value = match c {
                0x7B => {
                    self.pos += 1; // {
                    self.skip_whitespace();
                    if self.peek() == Some(unit('}')) {
                        self.pos += 1;
                        Value::from_object(Object::new())
                    } else {
                        let key = self.key(true)?;
                        open.push(Partial::Object(Object::new(), key));
                        continue;
                    }
                }
                0x5B => {
                    self.pos += 1; // [
                    self.skip_whitespace();
                    if self.peek() == Some(unit(']')) {
                        self.pos += 1;
                        Value::array(Vec::new())
                    } else {
                        open.push(Partial::Array(Vec::new()));
                        continue;
                    }
                }
                0x22 => Value::String(self.string()?),
                0x2D | 0x30..=0x39 => self.number()?,
                0x74 => self.literal("true", Value::Bool(true))?,
                0x66 => self.literal("false", Value::Bool(false))?,
                0x6E => self.literal("null", Value::Null)?,
                _ => return Err(self.unexpected()),
            };
            // Into the array or object around it, and out of each that ends there.
            loop {
                let Some(parent) = open.last_mut() else {
                    return Ok(value);
                };
                self.skip_whitespace();
                let next = self.peek();
                match parent {
                    Partial::Array(items) => {
                        items.push(value);
                        if next == Some(unit(',')) {
                            self.pos += 1;
                            self.skip_whitespace();
                            break;
                        }
                        if next != Some(unit(']')) {
                            return Err(self.error_at(Message::ExpectedCommaOrRBrack));
                        }
                    }
                    Partial::Object(object, key) => {
                        object.set(std::mem::take(key), value);
                        if next == Some(unit(',')) {
                            self.pos += 1;
                            self.skip_whitespace();
                            *key = self.key(false)?;
                            break;
                        }
                        if next != Some(unit('}')) {
                            return Err(self.error_at(Message::ExpectedCommaOrRBrace));
                        }
                    }
                }
                self.pos += 1; // ] or }
                value = match open.pop() {
                    Some(Partial::Array(items)) => Value::array(items),
                    Some(Partial::Object(object, _)) => Value::from_object(object),
                    None => return Ok(Value::Undefined),
                };
            }
        }
    }

    /// `"key":` and the whitespace after it.
    fn key(&mut self, first: bool) -> Result<JsString, JsString> {
        if self.peek() != Some(unit('"')) {
            return Err(self.error_at(if first {
                Message::ExpectedPropNameOrRBrace
            } else {
                Message::ExpectedDoubleQuotedPropertyName
            }));
        }
        let key = self.string()?;
        self.skip_whitespace();
        if self.peek() != Some(unit(':')) {
            return Err(self.error_at(Message::ExpectedColonAfterPropertyName));
        }
        self.pos += 1;
        self.skip_whitespace();
        Ok(key)
    }

    fn literal(&mut self, word: &str, value: Value) -> Result<Value, JsString> {
        for expected in word.encode_utf16() {
            if self.peek() != Some(expected) {
                return Err(self.unexpected());
            }
            self.pos += 1;
        }
        Ok(value)
    }

    fn string(&mut self) -> Result<JsString, JsString> {
        self.pos += 1; // "
        let mut out = Vec::new();
        loop {
            let Some(c) = self.peek() else {
                return Err(self.error_at(Message::UnterminatedString));
            };
            match c {
                0x22 => {
                    self.pos += 1;
                    return Ok(JsString::from_units(out));
                }
                0x5C => {
                    self.pos += 1;
                    let Some(escaped) = self.peek() else {
                        return Err(self.unexpected());
                    };
                    let decoded = match escaped {
                        0x22 | 0x5C | 0x2F => escaped,
                        0x62 => 0x08,
                        0x66 => 0x0C,
                        0x6E => 0x0A,
                        0x72 => 0x0D,
                        0x74 => 0x09,
                        0x75 => {
                            let mut code = 0u16;
                            for _ in 0..4 {
                                self.pos += 1;
                                let digit = self
                                    .peek()
                                    .and_then(|d| char::from_u32(u32::from(d)))
                                    .and_then(|d| d.to_digit(16));
                                match digit {
                                    Some(d) => code = code * 16 + d as u16,
                                    None => return Err(self.error_at(Message::BadUnicodeEscape)),
                                }
                            }
                            code
                        }
                        _ => return Err(self.error_at(Message::BadEscapedCharacter)),
                    };
                    out.push(decoded);
                    self.pos += 1;
                }
                0x00..=0x1F => return Err(self.error_at(Message::BadControlCharacter)),
                _ => {
                    out.push(c);
                    self.pos += 1;
                }
            }
        }
    }

    fn number(&mut self) -> Result<Value, JsString> {
        let start = self.pos;
        if self.peek() == Some(unit('-')) {
            self.pos += 1;
            if !self.peek().is_some_and(is_digit) {
                return Err(self.error_at(Message::NoNumberAfterMinusSign));
            }
        }
        if self.peek() == Some(unit('0')) {
            self.pos += 1;
            if self.peek().is_some_and(is_digit) {
                return Err(self.error_at(Message::UnexpectedNumber));
            }
        } else {
            self.digits();
        }
        if self.peek() == Some(unit('.')) {
            self.pos += 1;
            if !self.peek().is_some_and(is_digit) {
                return Err(self.error_at(Message::UnterminatedFractionalNumber));
            }
            self.digits();
        }
        if matches!(self.peek(), Some(0x65 | 0x45)) {
            self.pos += 1;
            if matches!(self.peek(), Some(0x2B | 0x2D)) {
                self.pos += 1;
            }
            if !self.peek().is_some_and(is_digit) {
                return Err(self.error_at(Message::ExponentPartMissingNumber));
            }
            self.digits();
        }
        let text: String = self.src[start..self.pos]
            .iter()
            .map(|&u| char::from(u as u8))
            .collect();
        Ok(Value::Number(
            text.parse().expect("a JSON number is a Rust float literal"),
        ))
    }

    fn digits(&mut self) {
        while self.peek().is_some_and(is_digit) {
            self.pos += 1;
        }
    }
}

fn is_digit(unit: u16) -> bool {
    (0x30..=0x39).contains(&unit)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_error(text: &str) -> String {
        parse(&JsString::from(text)).unwrap_err().to_string_lossy()
    }

    /// Reading, writing and freeing a value takes no stack, however deep it nests: on
    /// a thread of 128 KiB, where a recursion of 1,000 levels already ends the process.
    #[test]
    fn depth_takes_no_stack() {
        std::thread::Builder::new()
            .stack_size(128 << 10)
            .spawn(|| {
                for levels in [50_000, 1_000_000] {
                    for (open, leaf, close) in [
                        ("[", "", "]"),
                        ("{\"a\":", "1", "}"),
                        ("[{\"a\":", "[]", "}]"),
                    ] {
                        let text = open.repeat(levels) + leaf + &close.repeat(levels);
                        let text = JsString::from(text.as_str());
                        let value = parse(&text).unwrap();
                        assert!(stringify(&value).unwrap().unwrap() == text);
                        // Of two owners the first frees nothing.
                        drop(value.clone());
                        drop(value);
                        // What is read before an error is freed too.
                        assert!(parse(&JsString::from(open.repeat(levels).as_str())).is_err());
                    }
                }
            })
            .unwrap()
            .join()
            .unwrap();
    }

    /// The path of ancestors is kept in another way once it is long.
    #[test]
    fn a_circle_is_found_at_any_depth() {
        for levels in [1, 31, 32, 33, 34, 5_000] {
            let error = crate::realm::finishes(move || {
                let root = Value::array(Vec::new());
                let shared = Value::array(Vec::new());
                let mut inner = root.clone();
                for _ in 0..levels {
                    inner = Value::array(vec![shared.clone(), inner, shared.clone()]);
                }
                let fine = stringify(&inner).is_ok();
                if let Value::Array(items) = &root {
                    items.borrow().push(inner.clone());
                }
                let error = stringify(&inner).map(|_| ()).unwrap_err().to_string();
                if let Value::Array(items) = &root {
                    items.borrow().clear();
                }
                (fine, error)
            });
            assert_eq!(
                error,
                (
                    true,
                    "TypeError: Converting circular structure to JSON".to_owned()
                )
            );
        }
    }

    #[test]
    fn stringify_escapes_like_v8() {
        let value = Value::object(vec![
            ("a", Value::str("\u{2028}\u{1f}\"\\\n")),
            ("u", Value::Undefined),
            ("n", Value::Number(-0.0)),
            (
                "x",
                Value::array(vec![Value::Undefined, Value::Number(f64::NAN)]),
            ),
        ]);
        assert_eq!(
            stringify(&value).unwrap().unwrap().to_string_lossy(),
            "{\"a\":\"\u{2028}\\u001f\\\"\\\\\\n\",\"n\":0,\"x\":[null,null]}"
        );
        let lone = Value::String(JsString::from_units(vec![0xD800, 0x61]));
        assert_eq!(
            stringify(&lone).unwrap().unwrap().to_string_lossy(),
            "\"\\ud800a\""
        );
        assert!(stringify(&Value::Undefined).unwrap().is_none());
        let shared = Value::array(vec![]);
        let twice = Value::array(vec![shared.clone(), shared]);
        assert_eq!(
            stringify(&twice).unwrap().unwrap().to_string_lossy(),
            "[[],[]]"
        );
        let cycle = Value::array(vec![]);
        if let Value::Array(items) = &cycle {
            items.borrow().push(cycle.clone());
        }
        assert!(stringify(&cycle).is_err());
    }

    /// The object holding itself is borrowed while its properties are written.
    #[test]
    fn an_object_that_contains_itself_throws() {
        let errors = crate::realm::finishes(|| {
            let object = |inner: Option<Value>| {
                let value = Value::object(vec![("a", Value::Number(1.0))]);
                let held = inner.unwrap_or_else(|| value.clone());
                crate::js::set(&value, "b", held).unwrap();
                value
            };
            let own = object(None);
            let list = Value::array(vec![]);
            let through = object(Some(list.clone()));
            if let Value::Array(items) = &list {
                items.borrow().push(through.clone());
            }
            [own.clone(), Value::array(vec![own]), through, list].map(|value| stringify(&value))
        });
        for error in errors {
            assert_eq!(
                error,
                Err(TypeError(
                    "Converting circular structure to JSON".to_owned()
                ))
            );
        }
    }

    #[test]
    fn parses_and_keeps_javascript_key_order() {
        let value = parse(&JsString::from(
            r#"{"b":1,"a":[true,null,-0.5e3],"10":"ten","b":2}"#,
        ))
        .unwrap();
        assert_eq!(
            stringify(&value).unwrap().unwrap().to_string_lossy(),
            r#"{"10":"ten","b":2,"a":[true,null,-500]}"#
        );
    }

    #[test]
    fn error_messages_match_v8() {
        assert_eq!(parse_error(""), "Unexpected end of JSON input");
        assert_eq!(
            parse_error(r#"{"a":1,}"#),
            "Expected double-quoted property name in JSON at position 7 (line 1 column 8)"
        );
        assert_eq!(
            parse_error(r#"{"a": tru}"#),
            r#"Unexpected token '}', "{"a": tru}" is not valid JSON"#
        );
        assert_eq!(
            parse_error("{\r\n\"a\":1\r\n,}"),
            "Expected double-quoted property name in JSON at position 11 (line 3 column 2)"
        );
        assert_eq!(parse_error("NaN"), "\"NaN\" is not valid JSON");
        assert_eq!(
            parse_error("xaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"),
            r#"Unexpected token 'x', "xaaaaaaaaa"... is not valid JSON"#
        );
    }
}
