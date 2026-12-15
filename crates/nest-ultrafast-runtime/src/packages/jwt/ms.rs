//! ms 2.1.3's `parse(str)`, the only part jsonwebtoken runs (`timespan()`): a time span
//! as milliseconds, or `None` where ms answers `undefined`.
//!
//! ms reads the string with one regular expression,
//! `/^(-?(?:\d+)?\.?\d+) *(milliseconds?|msecs?|ms|seconds?|secs?|s|minutes?|mins?|m|hours?|hrs?|h|days?|d|weeks?|w|years?|yrs?|y)?$/i`
//! (after refusing strings longer than 100 UTF-16 units), and multiplies
//! `parseFloat()` of the number by the unit (a year is 365.25 days). [`parse`] is a
//! matcher of exactly that expression: `\d` is ASCII only, the spaces are U+0020 only,
//! and without the `u` flag `/i` folds ASCII letters only. `tests/jwt.rs` compares it
//! with ms on generated strings.

use crate::js::JsString;

const SECOND: f64 = 1000.0;
const MINUTE: f64 = SECOND * 60.0;
const HOUR: f64 = MINUTE * 60.0;
const DAY: f64 = HOUR * 24.0;
const WEEK: f64 = DAY * 7.0;
const YEAR: f64 = DAY * 365.25;

/// `parse(str)` of a string: milliseconds, or `None` (`undefined`).
pub fn parse(text: &JsString) -> Option<f64> {
    let units = text.units();
    if units.len() > 100 {
        return None;
    }
    let is_digit = |u: u16| (0x30..=0x39).contains(&u);
    let mut at = 0;
    if units.first() == Some(&0x2d) {
        at = 1;
    }
    let whole_start = at;
    while at < units.len() && is_digit(units[at]) {
        at += 1;
    }
    let whole = at - whole_start;
    // `(?:\d+)?\.?\d+`: digits, or digits (maybe none), a dot and at least one digit.
    if units.get(at) == Some(&0x2e) {
        let fraction_start = at + 1;
        let mut end = fraction_start;
        while end < units.len() && is_digit(units[end]) {
            end += 1;
        }
        if end == fraction_start {
            return None;
        }
        at = end;
    } else if whole == 0 {
        return None;
    }
    let number: String = units[..at].iter().map(|&u| char::from(u as u8)).collect();
    while units.get(at) == Some(&0x20) {
        at += 1;
    }
    let unit: Option<String> = units[at..]
        .iter()
        .map(|&u| {
            u8::try_from(u)
                .ok()
                .filter(u8::is_ascii_alphabetic)
                .map(|b| char::from(b.to_ascii_lowercase()))
        })
        .collect();
    let factor = match unit?.as_str() {
        "years" | "year" | "yrs" | "yr" | "y" => YEAR,
        "weeks" | "week" | "w" => WEEK,
        "days" | "day" | "d" => DAY,
        "hours" | "hour" | "hrs" | "hr" | "h" => HOUR,
        "minutes" | "minute" | "mins" | "min" | "m" => MINUTE,
        "seconds" | "second" | "secs" | "sec" | "s" => SECOND,
        "milliseconds" | "millisecond" | "msecs" | "msec" | "ms" | "" => 1.0,
        _ => return None,
    };
    // `parseFloat()` of what the expression matched: a decimal literal without exponent.
    let n: f64 = number.parse().ok()?;
    Some(if factor == 1.0 { n } else { n * factor })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(text: &str) -> Option<f64> {
        parse(&JsString::from(text))
    }

    #[test]
    fn reads_what_the_expression_matches() {
        assert_eq!(ms("1d"), Some(DAY));
        assert_eq!(ms("7 days"), Some(7.0 * DAY));
        assert_eq!(ms("1.5h"), Some(1.5 * HOUR));
        assert_eq!(ms(".5s"), Some(500.0));
        assert_eq!(ms("-1m"), Some(-MINUTE));
        assert_eq!(ms("10"), Some(10.0));
        assert_eq!(ms("10 "), Some(10.0));
        assert_eq!(ms("2 YRS"), Some(2.0 * YEAR));
        for bad in [
            "", "1.", "d", "1 d ", "1e3", "1x", " 1", "+1", "1..2", "1.2.3", "1ſ",
        ] {
            assert_eq!(ms(bad), None, "{bad:?}");
        }
        assert_eq!(ms(&"1".repeat(101)), None);
    }
}
