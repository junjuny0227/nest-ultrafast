//! Nest's built-in parse pipes and their options.

use crate::{
    exception::Thrown,
    js::{Value, number},
};

/// What every parse pipe takes besides its own options: `errorHttpStatusCode`, as the
/// exception class `HttpErrorByCode` maps it to (its status and default description),
/// and `optional`. `exceptionFactory` is not supported.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options {
    pub status: u16,
    pub error: &'static str,
    pub optional: bool,
}

impl Options {
    /// No options: `new HttpErrorByCode[400](message)`, a `BadRequestException`.
    pub const DEFAULT: Options = Options {
        status: 400,
        error: "Bad Request",
        optional: false,
    };

    pub const fn new(status: u16, error: &'static str, optional: bool) -> Options {
        Options {
            status,
            error,
            optional,
        }
    }

    /// `this.exceptionFactory(message)`
    fn fail(&self, message: &str) -> Thrown {
        Thrown::builtin(self.status, self.error, &[Value::str(message)])
    }

    /// `isNil(value) && this.options?.optional`: the value is returned as it is.
    fn skips(&self, value: &Value) -> bool {
        self.optional && value.is_nullish()
    }
}

/// `ParseIntPipe`
pub fn parse_int(value: Value, options: Options) -> Result<Value, Thrown> {
    if options.skips(&value) {
        return Ok(value);
    }
    // isNumeric: ['string', 'number'].includes(typeof value) &&
    //   /^-?\d+$/.test(String(value)) && isFinite(value)
    let text = match &value {
        Value::String(_) | Value::Number(_) => value.to_js_string()?,
        _ => return Err(options.fail(NUMERIC_EXPECTED)),
    };
    let units = text.units();
    let digits = units.strip_prefix(&[u16::from(b'-')]).unwrap_or(units);
    let all_digits = !digits.is_empty() && digits.iter().all(|&u| (0x30..=0x39).contains(&u));
    if !all_digits || !value.to_number()?.is_finite() {
        return Err(options.fail(NUMERIC_EXPECTED));
    }
    // `parseInt(String(value), 10)` of a decimal integer string is that number.
    Ok(Value::Number(number::from_js_string(&text)))
}

/// `ParseFloatPipe`
pub fn parse_float(value: Value, options: Options) -> Result<Value, Thrown> {
    if options.skips(&value) {
        return Ok(value);
    }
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
        return Err(options.fail(NUMERIC_EXPECTED));
    }
    // `parseFloat(String(value))` agrees with `Number(value)` on everything accepted above.
    Ok(Value::Number(value.to_number()?))
}

/// `ParseBoolPipe`
pub fn parse_bool(value: Value, options: Options) -> Result<Value, Thrown> {
    if options.skips(&value) {
        return Ok(value);
    }
    match &value {
        Value::Bool(_) => Ok(value),
        Value::String(s) if s.eq_str("true") => Ok(Value::Bool(true)),
        Value::String(s) if s.eq_str("false") => Ok(Value::Bool(false)),
        _ => Err(options.fail("Validation failed (boolean string is expected)")),
    }
}

/// `ParseUUIDPipe` with `version` (`None` or `"all"`: any version, Nil and Max).
pub fn parse_uuid(value: Value, version: Option<&str>, options: Options) -> Result<Value, Thrown> {
    if options.skips(&value) {
        return Ok(value);
    }
    // `isUUID(value, this.version)` throws for anything but a string.
    let Value::String(text) = &value else {
        return Err(options.fail("The value passed as UUID is not a string"));
    };
    let shown = version.filter(|v| *v != "all");
    let releases = crate::releases::get();
    let accepted = match shown {
        // `@nestjs/common` before 12.0.3: `all` is any 8-4-4-4-12 hexadecimal string.
        None if !releases.uuid_all => is_uuid_shape(text.units()),
        // Before 12.0.2: `3` takes any variant.
        Some("3") if !releases.uuid_v3_variant => {
            is_uuid_shape(text.units()) && text.units()[14] == u16::from(b'3')
        }
        _ => is_uuid(text.units(), shown),
    };
    if !accepted {
        let message = match shown {
            Some(v) => format!("Validation failed (uuid v {v} is expected)"),
            None => "Validation failed (uuid is expected)".to_owned(),
        };
        return Err(options.fail(&message));
    }
    Ok(value)
}

/// `ParseUUIDPipe.uuidRegExps[version].test(text)` of `@nestjs/common` 12, written out:
///
/// ```js
/// 4: /^[0-9A-F]{8}-[0-9A-F]{4}-4[0-9A-F]{3}-[89AB][0-9A-F]{3}-[0-9A-F]{12}$/i,
/// all: /^(?:[0-9A-F]{8}-[0-9A-F]{4}-[1-8][0-9A-F]{3}-[89AB][0-9A-F]{3}-[0-9A-F]{12}|
///        00000000-0000-0000-0000-000000000000|FFFFFFFF-FFFF-FFFF-FFFF-FFFFFFFFFFFF)$/i,
/// ```
///
/// `/i` without `/u` folds only ASCII letters onto ASCII ones, so a code unit matches
/// `[0-9A-F]` exactly when it is an ASCII hex digit. `version` is `"1"` to `"8"`, or
/// `None` for `all`. Older releases' `all` and `3` are in [`parse_uuid`].
fn is_uuid(units: &[u16], version: Option<&str>) -> bool {
    if !is_uuid_shape(units) {
        return false;
    }
    let digit = units[14];
    let variant = matches!(units[19], 0x38 | 0x39 | 0x41 | 0x42 | 0x61 | 0x62);
    match version {
        Some(v) => {
            let wanted = v.as_bytes();
            wanted.len() == 1 && digit == u16::from(wanted[0]) && variant
        }
        None => {
            let every = |pred: &dyn Fn(u16) -> bool| {
                units
                    .iter()
                    .enumerate()
                    .all(|(i, &u)| HYPHENS.contains(&i) || pred(u))
            };
            ((0x31..=0x38).contains(&digit) && variant)
                || every(&|u| u == u16::from(b'0'))
                || every(&|u| u == u16::from(b'F') || u == u16::from(b'f'))
        }
    }
}

const HYPHENS: [usize; 4] = [8, 13, 18, 23];

/// `/^[0-9A-F]{8}-[0-9A-F]{4}-[0-9A-F]{4}-[0-9A-F]{4}-[0-9A-F]{12}$/i`: the `all`
/// pattern of `@nestjs/common` before 12.0.3, and the shape every pattern starts from.
fn is_uuid_shape(units: &[u16]) -> bool {
    let hex = |u: u16| matches!(u, 0x30..=0x39 | 0x41..=0x46 | 0x61..=0x66);
    units.len() == 36
        && units.iter().enumerate().all(|(i, &u)| {
            if HYPHENS.contains(&i) {
                u == u16::from(b'-')
            } else {
                hex(u)
            }
        })
}

const NUMERIC_EXPECTED: &str = "Validation failed (numeric string is expected)";

#[cfg(test)]
mod tests {
    use super::*;

    const D: Options = Options::DEFAULT;

    fn ok(result: Result<Value, Thrown>) -> String {
        match result {
            Ok(value) => value.to_js_string().unwrap().to_string_lossy(),
            Err(thrown) => thrown.describe(),
        }
    }

    #[test]
    fn parse_int_like_nest() {
        assert_eq!(ok(parse_int(Value::str("42"), D)), "42");
        assert_eq!(ok(parse_int(Value::str("-12"), D)), "-12");
        assert_eq!(ok(parse_int(Value::Number(7.0), D)), "7");
        for bad in [
            Value::str("1.5"),
            Value::str(" 1"),
            Value::str(""),
            Value::Undefined,
            Value::Number(1.5),
        ] {
            assert!(ok(parse_int(bad, D)).starts_with("400 "));
        }
        assert!(ok(parse_int(Value::str(&"9".repeat(400)), D)).starts_with("400 "));
    }

    #[test]
    fn parse_float_like_nest() {
        assert_eq!(ok(parse_float(Value::str("1e21"), D)), "1e+21");
        assert_eq!(ok(parse_float(Value::str("-0"), D)), "0");
        assert_eq!(ok(parse_float(Value::str(".5"), D)), "0.5");
        for bad in ["0x10", " 1", "1 ", "", "Infinity", "1e999", "abc"] {
            assert!(
                ok(parse_float(Value::str(bad), D)).starts_with("400 "),
                "{bad}"
            );
        }
    }

    #[test]
    fn parse_bool_like_nest() {
        assert_eq!(ok(parse_bool(Value::str("true"), D)), "true");
        assert_eq!(ok(parse_bool(Value::Bool(false), D)), "false");
        assert!(ok(parse_bool(Value::str("TRUE"), D)).starts_with("400 "));
    }

    #[test]
    fn options_set_the_status_and_let_nil_through() {
        let teapot = Options::new(418, "I'm a teapot", false);
        assert_eq!(
            ok(parse_int(Value::str("x"), teapot)),
            r#"418 {"message":"Validation failed (numeric string is expected)","error":"I'm a teapot","statusCode":418}"#
        );
        let optional = Options::new(400, "Bad Request", true);
        assert_eq!(ok(parse_int(Value::Undefined, optional)), "undefined");
        assert_eq!(ok(parse_float(Value::Null, optional)), "null");
        assert_eq!(ok(parse_bool(Value::Undefined, optional)), "undefined");
        assert!(ok(parse_int(Value::Undefined, D)).starts_with("400 "));
        assert!(ok(parse_int(Value::str(""), optional)).starts_with("400 "));
    }

    /// R4: `all` before `@nestjs/common` 12.0.3 and `3` before 12.0.2.
    #[test]
    fn parse_uuid_follows_the_installed_release() {
        use crate::releases::{self, Releases};
        let any_shape = "11111111-1111-1111-1111-111111111111";
        let v3_any_variant = "a3bb189e-8bf9-3888-c912-ace4e6543002";
        let v3 = "a3bb189e-8bf9-3888-9912-ace4e6543002";
        let before_1203 = Releases {
            uuid_all: false,
            ..Releases::LATEST
        };
        let before_1202 = Releases {
            uuid_v3_variant: false,
            ..before_1203
        };
        let uuid = |text: &str, version: Option<&str>| ok(parse_uuid(Value::str(text), version, D));
        let expected = |shown: &str| {
            format!(
                r#"400 {{"message":"Validation failed (uuid{shown} is expected)","error":"Bad Request","statusCode":400}}"#
            )
        };
        assert_eq!(uuid(any_shape, None), expected(""));
        assert_eq!(uuid(v3_any_variant, Some("3")), expected(" v 3"));
        assert_eq!(
            releases::with(before_1203, || uuid(any_shape, None)),
            any_shape
        );
        assert_eq!(
            releases::with(before_1203, || uuid(v3_any_variant, Some("3"))),
            expected(" v 3")
        );
        assert_eq!(
            releases::with(before_1202, || uuid(v3_any_variant, Some("3"))),
            v3_any_variant
        );
        for record in [Releases::LATEST, before_1203, before_1202] {
            releases::with(record, || {
                assert_eq!(uuid(v3, Some("3")), v3);
                assert_eq!(
                    uuid("A3BB189E-8BF9-3888-9912-ACE4E6543002", None),
                    "A3BB189E-8BF9-3888-9912-ACE4E6543002"
                );
                assert_eq!(uuid(any_shape, Some("4")), expected(" v 4"));
                assert_eq!(uuid(v3, Some("4")), expected(" v 4"));
                assert_eq!(
                    uuid("a3bb189e-8bf9-4888-9912-ace4e654300g", None),
                    expected("")
                );
                assert_eq!(
                    uuid("a3bb189e8bf9-3888-9912-ace4e6543002-", None),
                    expected("")
                );
                assert_eq!(uuid(&any_shape[1..], None), expected(""));
                assert_eq!(
                    uuid("a3bb189e-8bf9-4888-9912-ace4e6543002", Some("3")),
                    expected(" v 3")
                );
            });
        }
    }

    #[test]
    fn parse_uuid_like_nest() {
        let v4 = "3b241101-e2bb-4255-8caf-4136c566a962";
        let v7 = "0190a6c5-7d2b-7cc2-9b2a-0d3c1f5e8a11";
        assert_eq!(ok(parse_uuid(Value::str(v4), None, D)), v4);
        assert_eq!(
            ok(parse_uuid(Value::str(&v4.to_uppercase()), Some("4"), D)),
            v4.to_uppercase()
        );
        assert_eq!(ok(parse_uuid(Value::str(v7), Some("all"), D)), v7);
        for nil_or_max in [
            "00000000-0000-0000-0000-000000000000",
            "ffffffff-FFFF-ffff-FFFF-ffffffffffff",
        ] {
            assert_eq!(ok(parse_uuid(Value::str(nil_or_max), None, D)), nil_or_max);
            assert!(ok(parse_uuid(Value::str(nil_or_max), Some("4"), D)).starts_with("400 "));
        }
        assert_eq!(
            ok(parse_uuid(Value::str(v7), Some("4"), D)),
            r#"400 {"message":"Validation failed (uuid v 4 is expected)","error":"Bad Request","statusCode":400}"#
        );
        for bad in [
            "3b241101-e2bb-4255-ccaf-4136c566a962",
            "3b241101-e2bb-9255-8caf-4136c566a962",
            "3b241101e2bb-4255-8caf-4136c566a9622",
            "3b241101-e2bb-4255-8caf-4136c566a96g",
            " 3b241101-e2bb-4255-8caf-4136c566a96",
            "",
        ] {
            assert_eq!(
                ok(parse_uuid(Value::str(bad), None, D)),
                r#"400 {"message":"Validation failed (uuid is expected)","error":"Bad Request","statusCode":400}"#,
                "{bad}"
            );
        }
        assert_eq!(
            ok(parse_uuid(Value::Undefined, Some("4"), D)),
            r#"400 {"message":"The value passed as UUID is not a string","error":"Bad Request","statusCode":400}"#
        );
        let optional = Options::new(400, "Bad Request", true);
        assert_eq!(
            ok(parse_uuid(Value::Undefined, None, optional)),
            "undefined"
        );
    }
}
