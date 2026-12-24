//! node-pg's values: pg-types 2.2.0's default text parsers (with postgres-array 2.0.0,
//! postgres-date 1.0.7 and postgres-bytea 1.0.1) for results, and node-pg 8.23.1's
//! `prepareValue` (`utils.js`) for parameters.
//!
//! What pg-types would turn into a value the runtime has no kind for (`interval` into a
//! `PostgresInterval`, `point`, `circle`) is refused (500 + log), as are `date` and
//! `timestamp` values (read in the process's local zone) and `Date` parameters (written
//! with the local offset) when that zone is not UTC ([`crate::js::date::local_zone`]).

use crate::{
    exception::Thrown,
    js::{
        self, JsString, Value,
        date::{self, local_zone, make_date, make_day, make_time, time_clip},
        json, node, number, number_format,
    },
};

use super::Param;

fn refuse(what: impl Into<String>) -> Thrown {
    Thrown::unsupported(what.into())
}

/// The JavaScript value node-pg gives for a column of type `oid` in text format
/// (`types.getTypeParser(oid, 'text')`).
pub fn parse(oid: u32, raw: &[u8]) -> Result<Value, Thrown> {
    let text = String::from_utf8_lossy(raw);
    let text = text.as_ref();
    Ok(match oid {
        // int8: a string (`parseBigInteger` returns the text either way).
        20 => Value::str(text),
        21 | 23 | 26 => parse_int(text)?,
        700 | 701 => Value::Number(parse_float(text)),
        16 => Value::Bool(parse_bool(text)),
        1082 | 1114 | 1184 => parse_date(text)?,
        17 => parse_bytea(text)?,
        114 | 3802 => parse_json(text)?,
        1000 => array(text, &|e| Ok(Value::Bool(parse_bool(e))))?,
        1001 => array(text, &parse_bytea)?,
        1005 | 1007 | 1028 => array(text, &parse_int)?,
        // `parseBigInteger(entry).trim()`
        1016 => array(text, &|e| Ok(Value::str(e.trim())))?,
        1021 | 1022 | 1231 => array(text, &|e| Ok(Value::Number(parse_float(e))))?,
        651 | 1014 | 1015 | 1008 | 1009 | 1040 | 1041 | 3907 | 2951 | 791 | 1183 | 1270 => {
            array(text, &|e| Ok(Value::str(e)))?
        }
        1115 | 1182 | 1185 => array(text, &parse_date)?,
        199 | 3807 => array(text, &parse_json)?,
        600 => {
            return Err(refuse(
                "a `point` column (pg-types makes an object `{ x, y }` of it)",
            ));
        }
        718 => return Err(refuse("a `circle` column (pg-types makes an object of it)")),
        1017 => return Err(refuse("a `point[]` column")),
        1186 | 1187 => {
            return Err(refuse(
                "an `interval` column (pg-types makes a `PostgresInterval` of it)",
            ));
        }
        _ => Value::str(text),
    })
}

fn parse_int(text: &str) -> Result<Value, Thrown> {
    js::parse_int(&Value::str(text), true)
}

fn parse_float(text: &str) -> f64 {
    number_format::parse_float(&JsString::from(text))
}

fn parse_bool(text: &str) -> bool {
    matches!(text, "TRUE" | "t" | "true" | "y" | "yes" | "on" | "1")
}

fn parse_json(text: &str) -> Result<Value, Thrown> {
    json::parse(&JsString::from(text))
        .map_err(|_| refuse("a `json` value that `JSON.parse` rejects"))
}

/// postgres-bytea: the `\x` hex form (the server's default `bytea_output`).
fn parse_bytea(text: &str) -> Result<Value, Thrown> {
    let Some(hex) = text.strip_prefix("\\x") else {
        return Err(refuse(
            "a `bytea` value in the escape format (`bytea_output = escape`)",
        ));
    };
    // `Buffer.from(hex, 'hex')` stops at the first pair that is no hex byte.
    let bytes = hex.as_bytes();
    let mut out = Vec::with_capacity(bytes.len() / 2);
    for pair in bytes.as_chunks::<2>().0 {
        let digit = |b: u8| (b as char).to_digit(16);
        match (digit(pair[0]), digit(pair[1])) {
            (Some(high), Some(low)) => out.push((high * 16 + low) as u8),
            _ => break,
        }
    }
    Ok(node::buffer(out))
}

/// postgres-array's `parse(source, transform)`: entries as `transform` makes them, an
/// unquoted `NULL` as `null`, nested arrays as arrays.
fn array(source: &str, transform: &dyn Fn(&str) -> Result<Value, Thrown>) -> Result<Value, Thrown> {
    let chars: Vec<char> = source.chars().collect();
    let (entries, _) = ArrayParser::new(&chars, transform).parse(false)?;
    Ok(Value::array(entries))
}

struct ArrayParser<'a> {
    source: &'a [char],
    transform: &'a dyn Fn(&str) -> Result<Value, Thrown>,
    position: usize,
    entries: Vec<Value>,
    recorded: String,
    dimension: i32,
}

impl<'a> ArrayParser<'a> {
    fn new(source: &'a [char], transform: &'a dyn Fn(&str) -> Result<Value, Thrown>) -> Self {
        ArrayParser {
            source,
            transform,
            position: 0,
            entries: Vec::new(),
            recorded: String::new(),
            dimension: 0,
        }
    }

    fn is_eof(&self) -> bool {
        self.position >= self.source.len()
    }

    /// `(character, escaped)`; `None` past the end (JavaScript's `undefined`).
    fn next_character(&mut self) -> (Option<char>, bool) {
        let character = self.source.get(self.position).copied();
        self.position += 1;
        if character == Some('\\') {
            let value = self.source.get(self.position).copied();
            self.position += 1;
            return (value, true);
        }
        (character, false)
    }

    fn new_entry(&mut self, include_empty: bool) -> Result<(), Thrown> {
        if !self.recorded.is_empty() || include_empty {
            let entry = std::mem::take(&mut self.recorded);
            let value = if entry == "NULL" && !include_empty {
                Value::Null
            } else {
                (self.transform)(&entry)?
            };
            self.entries.push(value);
        }
        Ok(())
    }

    fn consume_dimensions(&mut self) {
        if self.source.first() == Some(&'[') {
            while !self.is_eof() {
                if self.next_character().0 == Some('=') {
                    break;
                }
            }
        }
    }

    /// The entries and, for a nested array, how far it read.
    fn parse(mut self, nested: bool) -> Result<(Vec<Value>, usize), Thrown> {
        let mut quote = false;
        self.consume_dimensions();
        while !self.is_eof() {
            let (character, escaped) = self.next_character();
            match character {
                Some('{') if !quote => {
                    self.dimension += 1;
                    if self.dimension > 1 {
                        let rest = &self.source[self.position - 1..];
                        let (entries, position) =
                            ArrayParser::new(rest, self.transform).parse(true)?;
                        self.entries.push(Value::array(entries));
                        self.position += position - 2;
                    }
                }
                Some('}') if !quote => {
                    self.dimension -= 1;
                    if self.dimension == 0 {
                        self.new_entry(false)?;
                        if nested {
                            return Ok((self.entries, self.position));
                        }
                    }
                }
                Some('"') if !escaped => {
                    if quote {
                        self.new_entry(true)?;
                    }
                    quote = !quote;
                }
                Some(',') if !quote => self.new_entry(false)?,
                Some(c) => self.recorded.push(c),
                None => {}
            }
        }
        if self.dimension != 0 {
            return Err(refuse("an array value whose dimensions are not balanced"));
        }
        let position = self.position;
        Ok((self.entries, position))
    }
}

/// `true` when `year` is 0 to 99, which `Date.UTC`/`new Date(y, ...)` read as 1900 + y.
fn is_0_to_99(year: f64) -> bool {
    (0.0..100.0).contains(&year)
}

/// `Date.UTC(year, month, day, h, m, s, ms)` followed by postgres-date's
/// `setUTCFullYear(year)` for years 0 to 99, as a time value.
fn utc_time(year: f64, month: f64, day: f64, h: f64, m: f64, s: f64, ms: f64) -> f64 {
    let full = if is_0_to_99(year) {
        1900.0 + year
    } else {
        year
    };
    let time = make_date(make_day(full, month, day), make_time(h, m, s, ms.trunc()));
    let time = time_clip(time);
    if !is_0_to_99(year) || time.is_nan() {
        return time;
    }
    // `setUTCFullYear(year)`: the same month, date and time of day in `year`.
    let fields = date::fields(time);
    let within = fields.in_day as f64;
    time_clip(make_date(
        make_day(year, fields.month as f64, fields.date as f64),
        within,
    ))
}

/// postgres-date's `parseDate`.
fn parse_date(text: &str) -> Result<Value, Thrown> {
    if text == "infinity" {
        return Ok(Value::Number(f64::INFINITY));
    }
    if text == "-infinity" {
        return Ok(Value::Number(f64::NEG_INFINITY));
    }
    let Some(parts) = DateText::read(text) else {
        return Err(refuse(format!(
            "a date the server wrote as `{text}` (not the ISO `DateStyle`)"
        )));
    };
    let year = if parts.bc {
        -(parts.year - 1.0)
    } else {
        parts.year
    };
    let month = parts.month - 1.0;
    let Some((h, m, s, fraction)) = parts.time else {
        // `YYYY-MM-DD`: local midnight.
        local_zone()?;
        return Ok(Value::date(utc_time(
            year, month, parts.day, 0.0, 0.0, 0.0, 0.0,
        )));
    };
    let ms = fraction.map_or(0.0, |digits| 1000.0 * parse_float(&format!(".{digits}")));
    match time_zone_offset(text) {
        Some(offset) => {
            let time = utc_time(year, month, parts.day, h, m, s, ms);
            // `date.setTime(date.getTime() - offset)`
            let time = if offset != 0.0 {
                time_clip(time - offset)
            } else {
                time
            };
            Ok(Value::date(time))
        }
        None => {
            local_zone()?;
            Ok(Value::date(utc_time(year, month, parts.day, h, m, s, ms)))
        }
    }
}

/// What postgres-date's `DATE_TIME` (or `DATE`) regular expression reads from a value
/// the server wrote in the ISO `DateStyle`.
struct DateText<'a> {
    year: f64,
    month: f64,
    day: f64,
    time: Option<(f64, f64, f64, Option<&'a str>)>,
    bc: bool,
}

impl<'a> DateText<'a> {
    fn read(text: &'a str) -> Option<DateText<'a>> {
        let digits = |s: &'a str, n: Option<usize>| -> Option<(&'a str, &'a str)> {
            let end = s.find(|c: char| !c.is_ascii_digit()).unwrap_or(s.len());
            match n {
                Some(n) if end < n => None,
                Some(n) => Some((&s[..n], &s[n..])),
                None if end == 0 => None,
                None => Some((&s[..end], &s[end..])),
            }
        };
        let num = |s: &str| s.parse::<f64>().ok();
        let (year, rest) = digits(text, None)?;
        let rest = rest.strip_prefix('-')?;
        let (month, rest) = digits(rest, Some(2))?;
        let rest = rest.strip_prefix('-')?;
        let (day, rest) = digits(rest, Some(2))?;
        let (year, month, day) = (num(year)?, num(month)?, num(day)?);
        if rest.is_empty() || rest == " BC" {
            return Some(DateText {
                year,
                month,
                day,
                time: None,
                bc: rest == " BC",
            });
        }
        let rest = rest.strip_prefix(' ')?;
        let (h, rest) = digits(rest, Some(2))?;
        let rest = rest.strip_prefix(':')?;
        let (m, rest) = digits(rest, Some(2))?;
        let rest = rest.strip_prefix(':')?;
        let (s, rest) = digits(rest, Some(2))?;
        let (fraction, _) = match rest.strip_prefix('.') {
            Some(after) => {
                let (d, rest) = digits(after, None)?;
                (Some(d), rest)
            }
            None => (None, rest),
        };
        Some(DateText {
            year,
            month,
            day,
            time: Some((num(h)?, num(m)?, num(s)?, fraction)),
            bc: text.ends_with(" BC"),
        })
    }
}

/// postgres-date's `timeZoneOffset`: milliseconds east of UTC, or `None` for a value
/// without a zone.
fn time_zone_offset(text: &str) -> Option<f64> {
    if text.ends_with("+00") {
        return Some(0.0);
    }
    let time = text.split(' ').nth(1)?;
    // `/([Z+-])(\d{2})?:?(\d{2})?:?(\d{2})?/`
    let at = time.find(['Z', '+', '-'])?;
    let kind = &time[at..at + 1];
    if kind == "Z" {
        return Some(0.0);
    }
    let mut rest = &time[at + 1..];
    let mut groups: [Option<f64>; 3] = [None; 3];
    for (i, group) in groups.iter_mut().enumerate() {
        if i > 0 {
            rest = rest.strip_prefix(':').unwrap_or(rest);
        }
        if rest.len() >= 2 && rest.as_bytes()[..2].iter().all(u8::is_ascii_digit) {
            *group = rest[..2].parse().ok();
            rest = &rest[2..];
        }
    }
    // `parseInt(zone[2], 10)` of a missing group is NaN.
    let hours = groups[0].unwrap_or(f64::NAN);
    let offset = hours * 3600.0 + groups[1].unwrap_or(0.0) * 60.0 + groups[2].unwrap_or(0.0);
    let sign = if kind == "-" { -1.0 } else { 1.0 };
    Some(offset * sign * 1000.0)
}

/// node-pg's `prepareValue(value)` for one parameter.
pub fn prepare(value: &Value) -> Result<Param, Thrown> {
    Ok(match value {
        Value::Undefined | Value::Null => Param::Null,
        Value::Object(_) if node::bytes_of(value).is_some() => {
            Param::Binary(node::bytes_of(value).unwrap_or_default())
        }
        _ => Param::Text(prepare_text(value)?),
    })
}

/// `prepareValue` of a value that is neither nullish nor a `Buffer`: its text.
fn prepare_text(value: &Value) -> Result<String, Thrown> {
    match value {
        Value::Bool(b) => Ok(if *b { "true" } else { "false" }.to_owned()),
        Value::Number(n) => Ok(number::to_string(*n)),
        Value::String(s) => Ok(s.to_string_lossy()),
        Value::Array(_) => array_string(value),
        Value::Object(_) => {
            if let Some(time) = value.date_value() {
                return date_to_string(time);
            }
            let plain = matches!(value, Value::Object(object) if object.borrow().is_plain());
            if !plain {
                return Err(refuse(
                    "a query parameter that is an object other than a plain object, an array, a `Date` or a `Buffer`",
                ));
            }
            // `JSON.stringify(val)` (an object of the application has no `toPostgres`).
            match json::stringify(value) {
                Ok(Some(text)) => Ok(text.to_string_lossy()),
                Ok(None) => Err(refuse(
                    "a query parameter `JSON.stringify` makes nothing of",
                )),
                Err(_) => Err(refuse(
                    "a query parameter that `JSON.stringify` throws on (a cycle)",
                )),
            }
        }
        Value::Undefined | Value::Null => unreachable!("prepared as NULL"),
        Value::Promise(_) | Value::Observable(_) => {
            Err(refuse("a promise or an observable as a query parameter"))
        }
    }
}

/// node-pg's `arrayString`.
fn array_string(value: &Value) -> Result<String, Thrown> {
    let Value::Array(items) = value else {
        unreachable!("an array");
    };
    crate::stack::check()?;
    let items = items.borrow().clone();
    let mut out = String::from("{");
    for (i, item) in items.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        if item.is_nullish() {
            out.push_str("NULL");
        } else if matches!(item, Value::Array(_)) {
            out.push_str(&crate::stack::room(|| array_string(item))?);
        } else if let Some(bytes) = node::bytes_of(item) {
            out.push_str("\\\\x");
            for b in bytes {
                out.push_str(&format!("{b:02x}"));
            }
        } else {
            let text = prepare_text(item)?;
            out.push('"');
            out.push_str(&text.replace('\\', "\\\\").replace('"', "\\\""));
            out.push('"');
        }
    }
    out.push('}');
    Ok(out)
}

/// node-pg's `dateToString(date)`: local time with its offset (UTC only, `+00:00`).
fn date_to_string(time: f64) -> Result<String, Thrown> {
    if time.is_nan() {
        return Err(refuse(
            "an invalid `Date` as a query parameter (node-pg prints a deprecation warning and sends `NaN-NaN-...`)",
        ));
    }
    local_zone()?;
    let fields = date::fields(time);
    let mut year = fields.year;
    let bc = year < 1;
    if bc {
        year = year.abs() + 1;
    }
    let mut out = format!(
        "{year:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}+00:00",
        fields.month + 1,
        fields.date,
        fields.hour,
        fields.minute,
        fields.second,
        fields.millis,
    );
    if bc {
        out.push_str(" BC");
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn json(value: &Value) -> String {
        json::stringify(value).unwrap().unwrap().to_string_lossy()
    }

    #[test]
    fn arrays_are_read_like_postgres_array() {
        let _realm = crate::realm::enter();
        let strings = |text: &str| json(&array(text, &|e| Ok(Value::str(e))).unwrap());
        assert_eq!(strings("{}"), "[]");
        assert_eq!(
            strings(r#"{"b,c","\"q\"",NULL,"NULL",""}"#),
            r#"["b,c","\"q\"",null,"NULL",""]"#
        );
        assert_eq!(strings("{{1,2},{3,4}}"), r#"[["1","2"],["3","4"]]"#);
        assert_eq!(strings("[0:1]={a,b}"), r#"["a","b"]"#);
        assert_eq!(strings(r#"{"a\\b"}"#), r#"["a\\b"]"#);
    }

    #[test]
    fn zone_offsets_are_read_like_postgres_date() {
        assert_eq!(time_zone_offset("2024-01-01 00:00:00+00"), Some(0.0));
        assert_eq!(
            time_zone_offset("2024-01-01 00:00:00.5+05:30"),
            Some(19_800_000.0)
        );
        assert_eq!(
            time_zone_offset("2024-01-01 00:00:00-03"),
            Some(-10_800_000.0)
        );
        assert_eq!(time_zone_offset("2024-01-01 00:00:00"), None);
    }

    #[test]
    fn timestamptz_values_become_dates() {
        let _realm = crate::realm::enter();
        let iso = |text: &str| match parse_date(text).unwrap() {
            Value::Number(n) => n.to_string(),
            v => date::iso_string(v.date_value().unwrap()),
        };
        assert_eq!(iso("2024-02-29 13:14:15.1+02"), "2024-02-29T11:14:15.100Z");
        assert_eq!(
            iso("2024-02-29 13:14:15.123456+00"),
            "2024-02-29T13:14:15.123Z"
        );
        assert_eq!(iso("0001-01-01 00:00:00+00"), "0001-01-01T00:00:00.000Z");
        assert_eq!(iso("0000-02-29 00:00:00+00"), "0000-03-01T00:00:00.000Z");
        assert_eq!(
            iso("2024-01-01 00:00:00+00 BC"),
            "-002023-01-01T00:00:00.000Z"
        );
        assert_eq!(iso("infinity"), "inf");
    }
}
