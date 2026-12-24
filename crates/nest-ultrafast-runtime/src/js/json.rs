//! `JSON.stringify` and `JSON.parse` with V8's exact output and error messages.

use super::{JsString, Object, TypeError, Value, number};

/// `JSON.stringify(value)`; `Ok(None)` is `undefined` (nothing to serialize). A value
/// that contains itself is V8's `TypeError` (only its first line: the rest names the
/// path, which only ever reaches a log).
pub fn stringify(value: &Value) -> Result<Option<JsString>, TypeError> {
    let mut out = JsString::new();
    let mut stack = Vec::new();
    Ok(write_value(value, &mut out, &mut stack)?.then_some(out))
}

fn write_value(
    value: &Value,
    out: &mut JsString,
    stack: &mut Vec<usize>,
) -> Result<bool, TypeError> {
    // An object further up is borrowed by `write_inner`: found here, before anything
    // below borrows it again and waits for ever. (What `toJSON()` replaces is never on
    // the stack.)
    let address = value.address();
    if address.is_some_and(|address| stack.contains(&address)) {
        return Err(TypeError(
            "Converting circular structure to JSON".to_owned(),
        ));
    }
    // `toJSON()` of a `Date`: `toISOString()`, `null` for an invalid date.
    if let Some(time) = value.date_value() {
        if time.is_finite() {
            quote(&JsString::from(super::date::iso_string(time).as_str()), out);
        } else {
            out.push_str("null");
        }
        return Ok(true);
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
            Some(Ok(json)) => return write_value(&json, out, stack),
            Some(Err(refused)) => return Err(TypeError::refusal(&refused)),
            None => {}
        }
    }
    if let Some(address) = address {
        stack.push(address);
    }
    let written = write_inner(value, out, stack);
    if address.is_some() {
        stack.pop();
    }
    written
}

fn write_inner(
    value: &Value,
    out: &mut JsString,
    stack: &mut Vec<usize>,
) -> Result<bool, TypeError> {
    match value {
        Value::Undefined => return Ok(false),
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Number(n) if n.is_finite() => out.push_str(&number::to_string(*n)),
        Value::Number(_) => out.push_str("null"),
        Value::String(s) => quote(s, out),
        Value::Array(items) => {
            out.push_str("[");
            for (i, item) in items.borrow().iter().enumerate() {
                if i > 0 {
                    out.push_str(",");
                }
                if !write_value(item, out, stack)? {
                    out.push_str("null");
                }
            }
            out.push_str("]");
        }
        Value::Object(object) => {
            out.push_str("{");
            let mut first = true;
            for (key, item) in object.borrow().entries() {
                if matches!(item, Value::Undefined) {
                    continue;
                }
                if !first {
                    out.push_str(",");
                }
                first = false;
                quote(key, out);
                out.push_str(":");
                write_value(item, out, stack)?;
            }
            out.push_str("}");
        }
        // No own enumerable properties.
        Value::Promise(_) | Value::Observable(_) => out.push_str("{}"),
    }
    Ok(true)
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

    fn value(&mut self) -> Result<Value, JsString> {
        let Some(c) = self.peek() else {
            return Err(self.unexpected());
        };
        match c {
            0x7B => self.object(),
            0x5B => self.array(),
            0x22 => self.string().map(Value::String),
            0x2D | 0x30..=0x39 => self.number(),
            0x74 => self.literal("true", Value::Bool(true)),
            0x66 => self.literal("false", Value::Bool(false)),
            0x6E => self.literal("null", Value::Null),
            _ => Err(self.unexpected()),
        }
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

    fn object(&mut self) -> Result<Value, JsString> {
        self.pos += 1; // {
        let mut object = Object::new();
        self.skip_whitespace();
        if self.peek() == Some(unit('}')) {
            self.pos += 1;
            return Ok(Value::from_object(object));
        }
        let mut first = true;
        loop {
            if self.peek() != Some(unit('"')) {
                return Err(self.error_at(if first {
                    Message::ExpectedPropNameOrRBrace
                } else {
                    Message::ExpectedDoubleQuotedPropertyName
                }));
            }
            first = false;
            let key = self.string()?;
            self.skip_whitespace();
            if self.peek() != Some(unit(':')) {
                return Err(self.error_at(Message::ExpectedColonAfterPropertyName));
            }
            self.pos += 1;
            self.skip_whitespace();
            let value = self.value()?;
            object.set(key, value);
            self.skip_whitespace();
            match self.peek() {
                Some(c) if c == unit(',') => {
                    self.pos += 1;
                    self.skip_whitespace();
                }
                Some(c) if c == unit('}') => {
                    self.pos += 1;
                    return Ok(Value::from_object(object));
                }
                _ => return Err(self.error_at(Message::ExpectedCommaOrRBrace)),
            }
        }
    }

    fn array(&mut self) -> Result<Value, JsString> {
        self.pos += 1; // [
        let mut items = Vec::new();
        self.skip_whitespace();
        if self.peek() == Some(unit(']')) {
            self.pos += 1;
            return Ok(Value::array(items));
        }
        loop {
            items.push(self.value()?);
            self.skip_whitespace();
            match self.peek() {
                Some(c) if c == unit(',') => {
                    self.pos += 1;
                    self.skip_whitespace();
                }
                Some(c) if c == unit(']') => {
                    self.pos += 1;
                    return Ok(Value::array(items));
                }
                _ => return Err(self.error_at(Message::ExpectedCommaOrRBrack)),
            }
        }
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
