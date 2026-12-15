//! `String.prototype` methods, on UTF-16 code units as V8 runs them.
//!
//! Each takes the receiver already converted (`ToString(this)`: the frontend only calls
//! them on strings, the dynamic dispatch of [`super::builtins`] only on string values)
//! and its arguments in order; argument conversions happen in the spec's order, since a
//! conversion can throw (`ToString` of an object with a null prototype).

use super::case_table::{CASE_IGNORABLE, CASED, LOWER, UPPER};

/// The Unicode version of the case mappings (Node 26's, `process.versions.unicode`).
pub use super::case_table::UNICODE;
use super::number::{is_js_whitespace, trim_start};
use super::{JsString, TypeError, Value};
use crate::exception::Thrown;

/// V8's `String::kMaxLength` on 64-bit platforms: longer results throw
/// `RangeError: Invalid string length`.
pub const MAX_LENGTH: f64 = 536_870_888.0;

fn arg(args: &[Value], index: usize) -> Value {
    args.get(index).cloned().unwrap_or(Value::Undefined)
}

/// `ToIntegerOrInfinity`
pub fn to_integer(value: &Value) -> Result<f64, TypeError> {
    let n = value.to_number()?;
    Ok(if n.is_nan() { 0.0 } else { n.trunc() + 0.0 })
}

/// A relative index (`slice`, `at`): negative counts from `len`, clamped to `0..=len`.
fn relative(n: f64, len: usize) -> usize {
    let len_f = len as f64;
    let at = if n < 0.0 {
        (len_f + n).max(0.0)
    } else {
        n.min(len_f)
    };
    at as usize
}

fn clamp(n: f64, len: usize) -> usize {
    n.max(0.0).min(len as f64) as usize
}

fn string(units: &[u16]) -> Value {
    Value::String(JsString::from_units(units.to_vec()))
}

/// Its text is V8's exactly (tests/builtins.rs), so a caught one reads as in Node.
fn invalid_length() -> Thrown {
    Thrown::exact_error("RangeError: Invalid string length")
}

/// `StringIndexOf(string, search, from)`
pub fn index_of(units: &[u16], search: &[u16], from: usize) -> Option<usize> {
    if search.is_empty() {
        return (from <= units.len()).then_some(from);
    }
    if search.len() > units.len() {
        return None;
    }
    (from..=units.len() - search.len()).find(|&i| units[i..].starts_with(search))
}

pub fn trim(s: &JsString) -> Value {
    string(super::number::trim(s.units()))
}

pub fn trim_start_value(s: &JsString) -> Value {
    string(trim_start(s.units()))
}

pub fn trim_end(s: &JsString) -> Value {
    let units = s.units();
    let end = units
        .iter()
        .rposition(|&u| !is_js_whitespace(u))
        .map_or(0, |i| i + 1);
    string(&units[..end])
}

/// `slice(start, end)`
pub fn slice(s: &JsString, args: &[Value]) -> Result<Value, Thrown> {
    let len = s.len();
    let start = relative(to_integer(&arg(args, 0))?, len);
    let end = match arg(args, 1) {
        Value::Undefined => len,
        end => relative(to_integer(&end)?, len),
    };
    Ok(string(if start < end {
        &s.units()[start..end]
    } else {
        &[]
    }))
}

/// `substring(start, end)`
pub fn substring(s: &JsString, args: &[Value]) -> Result<Value, Thrown> {
    let len = s.len();
    let start = clamp(to_integer(&arg(args, 0))?, len);
    let end = match arg(args, 1) {
        Value::Undefined => len,
        end => clamp(to_integer(&end)?, len),
    };
    let (from, to) = (start.min(end), start.max(end));
    Ok(string(&s.units()[from..to]))
}

/// `substr(start, length)` (Annex B)
pub fn substr(s: &JsString, args: &[Value]) -> Result<Value, Thrown> {
    let len = s.len();
    let start = relative(to_integer(&arg(args, 0))?, len);
    let length = match arg(args, 1) {
        Value::Undefined => len as f64,
        length => to_integer(&length)?,
    };
    let end = (start as f64 + length).min(len as f64);
    Ok(string(if (start as f64) < end {
        &s.units()[start..end as usize]
    } else {
        &[]
    }))
}

/// `includes`, `startsWith`, `endsWith`, `indexOf`, `lastIndexOf`.
#[derive(Clone, Copy)]
pub enum Search {
    Includes,
    StartsWith,
    EndsWith,
    IndexOf,
    LastIndexOf,
}

pub fn search(s: &JsString, kind: Search, args: &[Value]) -> Result<Value, Thrown> {
    let units = s.units();
    let len = units.len();
    let needle = arg(args, 0).to_js_string()?;
    let needle = needle.units();
    let position = arg(args, 1);
    Ok(match kind {
        Search::Includes | Search::IndexOf => {
            let from = clamp(to_integer(&position)?, len);
            let found = index_of(units, needle, from);
            match kind {
                Search::Includes => Value::Bool(found.is_some()),
                _ => Value::Number(found.map_or(-1.0, |i| i as f64)),
            }
        }
        Search::StartsWith => {
            let from = clamp(to_integer(&position)?, len);
            Value::Bool(units[from..].starts_with(needle))
        }
        Search::EndsWith => {
            let end = match position {
                Value::Undefined => len,
                end => clamp(to_integer(&end)?, len),
            };
            Value::Bool(units[..end].ends_with(needle))
        }
        Search::LastIndexOf => {
            let n = position.to_number()?;
            let from = if n.is_nan() {
                len
            } else {
                clamp(n.trunc(), len)
            };
            let last = len.checked_sub(needle.len()).map(|max| from.min(max));
            let found =
                last.and_then(|last| (0..=last).rev().find(|&i| units[i..].starts_with(needle)));
            Value::Number(found.map_or(-1.0, |i| i as f64))
        }
    })
}

/// `padStart(maxLength, fillString)` and `padEnd(...)`
pub fn pad(s: &JsString, at_start: bool, args: &[Value]) -> Result<Value, Thrown> {
    let max = to_integer(&arg(args, 0))?;
    let len = s.len();
    if max <= len as f64 {
        return Ok(Value::String(s.clone()));
    }
    let fill = match arg(args, 1) {
        Value::Undefined => JsString::from(" "),
        fill => fill.to_js_string()?,
    };
    if fill.is_empty() {
        return Ok(Value::String(s.clone()));
    }
    if max > MAX_LENGTH {
        return Err(invalid_length());
    }
    let fill_len = max as usize - len;
    let padding: Vec<u16> = fill
        .units()
        .iter()
        .copied()
        .cycle()
        .take(fill_len)
        .collect();
    let mut out = Vec::with_capacity(max as usize);
    if at_start {
        out.extend_from_slice(&padding);
        out.extend_from_slice(s.units());
    } else {
        out.extend_from_slice(s.units());
        out.extend_from_slice(&padding);
    }
    Ok(Value::String(JsString::from_units(out)))
}

/// `repeat(count)`
pub fn repeat(s: &JsString, args: &[Value]) -> Result<Value, Thrown> {
    let value = arg(args, 0);
    let count = to_integer(&value)?;
    if count < 0.0 || count == f64::INFINITY {
        // V8 prints the argument as given (`-1.5`), not the integer.
        return Err(Thrown::exact_error(format!(
            "RangeError: Invalid count value: {}",
            value.to_js_string()?
        )));
    }
    if s.is_empty() || count == 0.0 {
        return Ok(Value::str(""));
    }
    if s.len() as f64 * count > MAX_LENGTH {
        return Err(invalid_length());
    }
    Ok(Value::String(JsString::from_units(
        s.units().repeat(count as usize),
    )))
}

/// `charAt(pos)`, `charCodeAt(pos)`, `codePointAt(pos)`, `at(index)`
#[derive(Clone, Copy)]
pub enum Unit {
    CharAt,
    CharCodeAt,
    CodePointAt,
    At,
}

pub fn unit(s: &JsString, kind: Unit, args: &[Value]) -> Result<Value, Thrown> {
    let units = s.units();
    let n = to_integer(&arg(args, 0))?;
    let index = match kind {
        Unit::At if n < 0.0 => units.len() as f64 + n,
        _ => n,
    };
    let found = (index >= 0.0 && index < units.len() as f64).then_some(index as usize);
    Ok(match (kind, found) {
        (Unit::CharAt, None) => Value::str(""),
        (Unit::CharAt | Unit::At, Some(i)) => string(&units[i..=i]),
        (Unit::CharCodeAt, None) => Value::Number(f64::NAN),
        (Unit::CharCodeAt, Some(i)) => Value::Number(f64::from(units[i])),
        (Unit::CodePointAt | Unit::At, None) => Value::Undefined,
        (Unit::CodePointAt, Some(i)) => {
            let first = units[i];
            let second = units.get(i + 1).copied();
            Value::Number(match second {
                Some(low) if is_high(first) && is_low(low) => f64::from(combine(first, low)),
                _ => f64::from(first),
            })
        }
    })
}

/// `split(separator, limit)` with a string separator.
pub fn split(s: &JsString, args: &[Value]) -> Result<Value, Thrown> {
    let limit = match arg(args, 1) {
        Value::Undefined => u32::MAX,
        limit => to_uint32(limit.to_number()?),
    } as usize;
    let separator = arg(args, 0);
    let separator = match separator {
        Value::Undefined => None,
        separator => Some(separator.to_js_string()?),
    };
    if limit == 0 {
        return Ok(Value::array(Vec::new()));
    }
    let Some(separator) = separator else {
        return Ok(Value::array(vec![Value::String(s.clone())]));
    };
    let units = s.units();
    let sep = separator.units();
    if sep.is_empty() {
        return Ok(Value::array(
            units.iter().take(limit).map(|&u| string(&[u])).collect(),
        ));
    }
    if units.is_empty() {
        return Ok(Value::array(vec![Value::String(s.clone())]));
    }
    let mut parts = Vec::new();
    let mut start = 0;
    while let Some(found) = index_of(units, sep, start) {
        parts.push(string(&units[start..found]));
        if parts.len() == limit {
            return Ok(Value::array(parts));
        }
        start = found + sep.len();
    }
    parts.push(string(&units[start..]));
    Ok(Value::array(parts))
}

/// `ToUint32`
fn to_uint32(n: f64) -> u32 {
    if !n.is_finite() {
        return 0;
    }
    n.trunc().rem_euclid(4_294_967_296.0) as u32
}

/// `GetSubstitution(matched, str, position, « », undefined, replacement)`: the `$`
/// patterns of a string replacement with no captures (`$1` and `$<` stay as written).
fn substitute(
    out: &mut Vec<u16>,
    units: &[u16],
    position: usize,
    matched: usize,
    template: &[u16],
) {
    let dollar = u16::from(b'$');
    let mut i = 0;
    while i < template.len() {
        let unit = template[i];
        if unit == dollar && i + 1 < template.len() {
            let next = template[i + 1];
            let tail = position + matched;
            match u8::try_from(next).unwrap_or(0) {
                b'$' => out.push(dollar),
                b'&' => out.extend_from_slice(&units[position..tail]),
                b'`' => out.extend_from_slice(&units[..position]),
                b'\'' => out.extend_from_slice(&units[tail.min(units.len())..]),
                _ => {
                    out.push(dollar);
                    i += 1;
                    continue;
                }
            }
            i += 2;
        } else {
            out.push(unit);
            i += 1;
        }
    }
}

/// `replace(searchValue, replaceValue)` and `replaceAll(...)` with string arguments.
pub fn replace(s: &JsString, all: bool, args: &[Value]) -> Result<Value, Thrown> {
    let search = arg(args, 0).to_js_string()?;
    let replacement = arg(args, 1).to_js_string()?;
    let units = s.units();
    let needle = search.units();
    let mut positions = Vec::new();
    let advance = needle.len().max(1);
    let mut from = 0;
    while let Some(found) = index_of(units, needle, from) {
        positions.push(found);
        if !all {
            break;
        }
        from = found + advance;
    }
    if positions.is_empty() {
        return Ok(Value::String(s.clone()));
    }
    let mut out = Vec::with_capacity(units.len());
    let mut end = 0;
    for position in positions {
        out.extend_from_slice(&units[end..position]);
        substitute(&mut out, units, position, needle.len(), replacement.units());
        end = position + needle.len();
    }
    out.extend_from_slice(&units[end..]);
    if out.len() as f64 > MAX_LENGTH {
        return Err(invalid_length());
    }
    Ok(Value::String(JsString::from_units(out)))
}

/// `concat(...strings)`
pub fn concat(s: &JsString, args: &[Value]) -> Result<Value, Thrown> {
    let mut out = s.clone();
    for value in args {
        out.push_js(&value.to_js_string()?);
    }
    if out.len() as f64 > MAX_LENGTH {
        return Err(invalid_length());
    }
    Ok(Value::String(out))
}

fn is_high(unit: u16) -> bool {
    (0xD800..=0xDBFF).contains(&unit)
}

fn is_low(unit: u16) -> bool {
    (0xDC00..=0xDFFF).contains(&unit)
}

fn combine(high: u16, low: u16) -> u32 {
    0x10000 + ((u32::from(high) - 0xD800) << 10) + (u32::from(low) - 0xDC00)
}

/// The code points of `units` with their start index; a lone surrogate is its own.
fn code_points(units: &[u16]) -> Vec<(usize, u32)> {
    let mut out = Vec::with_capacity(units.len());
    let mut i = 0;
    while i < units.len() {
        let unit = units[i];
        match units.get(i + 1) {
            Some(&low) if is_high(unit) && is_low(low) => {
                out.push((i, combine(unit, low)));
                i += 2;
            }
            _ => {
                out.push((i, u32::from(unit)));
                i += 1;
            }
        }
    }
    out
}

fn push_code_point(out: &mut Vec<u16>, cp: u32) {
    match char::from_u32(cp) {
        Some(c) => {
            let mut buffer = [0; 2];
            out.extend_from_slice(c.encode_utf16(&mut buffer));
        }
        // A lone surrogate stays as it is.
        None => out.push(cp as u16),
    }
}

fn in_ranges(ranges: &[(u32, u32)], cp: u32) -> bool {
    ranges
        .binary_search_by(|&(start, end)| {
            if end < cp {
                std::cmp::Ordering::Less
            } else if start > cp {
                std::cmp::Ordering::Greater
            } else {
                std::cmp::Ordering::Equal
            }
        })
        .is_ok()
}

fn mapping(table: &'static [(u32, &'static [u32])], cp: u32) -> Option<&'static [u32]> {
    table
        .binary_search_by_key(&cp, |&(from, _)| from)
        .ok()
        .map(|i| table[i].1)
}

/// ICU's context test for the final sigma: skipping case-ignorable code points, the next
/// one in that direction is cased (a code point counted as cased is never skipped).
fn cased_letter_beside(points: &[(usize, u32)], at: usize, forward: bool) -> bool {
    let mut i = at;
    loop {
        let next = if forward {
            i += 1;
            points.get(i)
        } else if i == 0 {
            None
        } else {
            i -= 1;
            points.get(i)
        };
        let Some(&(_, cp)) = next else {
            return false;
        };
        if in_ranges(CASED, cp) {
            return true;
        }
        if !in_ranges(CASE_IGNORABLE, cp) {
            return false;
        }
    }
}

/// `toUpperCase()` / `toLowerCase()`: the full mappings of the Unicode version of
/// Node's ICU ([`super::case_table`]), and the final sigma rule for `Σ`.
pub fn change_case(s: &JsString, upper: bool) -> Value {
    let units = s.units();
    let mut out = Vec::with_capacity(units.len());
    if units.iter().all(|&u| u < 0x80) {
        out.extend(units.iter().map(|&u| {
            let b = u as u8;
            u16::from(if upper {
                b.to_ascii_uppercase()
            } else {
                b.to_ascii_lowercase()
            })
        }));
        return Value::String(JsString::from_units(out));
    }
    let points = code_points(units);
    for (index, &(_, cp)) in points.iter().enumerate() {
        if !upper
            && cp == 0x03A3
            && cased_letter_beside(&points, index, false)
            && !cased_letter_beside(&points, index, true)
        {
            out.push(0x03C2);
            continue;
        }
        match mapping(if upper { UPPER } else { LOWER }, cp) {
            Some(to) => to.iter().for_each(|&c| push_code_point(&mut out, c)),
            None => push_code_point(&mut out, cp),
        }
    }
    Value::String(JsString::from_units(out))
}
