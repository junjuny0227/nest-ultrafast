//! Nest's built-in parse pipes, without options.

use crate::{
    exception::Thrown,
    js::{Value, number},
};

/// `ParseIntPipe`
pub fn parse_int(value: Value) -> Result<Value, Thrown> {
    // isNumeric: ['string', 'number'].includes(typeof value) &&
    //   /^-?\d+$/.test(String(value)) && isFinite(value)
    let text = match &value {
        Value::String(_) | Value::Number(_) => value.to_js_string()?,
        _ => return Err(numeric_expected()),
    };
    let units = text.units();
    let digits = units.strip_prefix(&[u16::from(b'-')]).unwrap_or(units);
    let all_digits = !digits.is_empty() && digits.iter().all(|&u| (0x30..=0x39).contains(&u));
    if !all_digits || !value.to_number()?.is_finite() {
        return Err(numeric_expected());
    }
    // `parseInt(String(value), 10)` of a decimal integer string is that number.
    Ok(Value::Number(number::from_js_string(&text)))
}

/// `ParseFloatPipe`
pub fn parse_float(value: Value) -> Result<Value, Thrown> {
    let numeric = match &value {
        Value::Number(n) => n.is_finite(),
        Value::String(s) => {
            let units = s.units();
            let trimmed = number::trim(units);
            let prefixed = ["0x", "0X", "0b", "0B", "0o", "0O"]
                .iter()
                .any(|p| units.starts_with(&p.encode_utf16().collect::<Vec<_>>()));
            !units.is_empty()
                && trimmed.len() == units.len()
                && !prefixed
                && number::from_js_string(s).is_finite()
        }
        _ => false,
    };
    if !numeric {
        return Err(numeric_expected());
    }
    // `parseFloat(String(value))` agrees with `Number(value)` on everything accepted above.
    Ok(Value::Number(value.to_number()?))
}

/// `ParseBoolPipe`
pub fn parse_bool(value: Value) -> Result<Value, Thrown> {
    match &value {
        Value::Bool(_) => Ok(value),
        Value::String(s) if s.eq_str("true") => Ok(Value::Bool(true)),
        Value::String(s) if s.eq_str("false") => Ok(Value::Bool(false)),
        _ => Err(Thrown::bad_request_message(Value::str(
            "Validation failed (boolean string is expected)",
        ))),
    }
}

fn numeric_expected() -> Thrown {
    Thrown::bad_request_message(Value::str("Validation failed (numeric string is expected)"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok(result: Result<Value, Thrown>) -> String {
        match result {
            Ok(value) => value.to_js_string().unwrap().to_string_lossy(),
            Err(thrown) => thrown.describe(),
        }
    }

    #[test]
    fn parse_int_like_nest() {
        assert_eq!(ok(parse_int(Value::str("42"))), "42");
        assert_eq!(ok(parse_int(Value::str("-12"))), "-12");
        assert_eq!(ok(parse_int(Value::Number(7.0))), "7");
        for bad in [
            Value::str("1.5"),
            Value::str(" 1"),
            Value::str(""),
            Value::Undefined,
            Value::Number(1.5),
        ] {
            assert!(ok(parse_int(bad)).starts_with("400 "));
        }
        assert!(ok(parse_int(Value::str(&"9".repeat(400)))).starts_with("400 "));
    }

    #[test]
    fn parse_float_like_nest() {
        assert_eq!(ok(parse_float(Value::str("1e21"))), "1e+21");
        assert_eq!(ok(parse_float(Value::str("-0"))), "0");
        assert_eq!(ok(parse_float(Value::str(".5"))), "0.5");
        for bad in ["0x10", " 1", "1 ", "", "Infinity", "1e999", "abc"] {
            assert!(
                ok(parse_float(Value::str(bad))).starts_with("400 "),
                "{bad}"
            );
        }
    }

    #[test]
    fn parse_bool_like_nest() {
        assert_eq!(ok(parse_bool(Value::str("true"))), "true");
        assert_eq!(ok(parse_bool(Value::Bool(false))), "false");
        assert!(ok(parse_bool(Value::str("TRUE"))).starts_with("400 "));
    }
}
