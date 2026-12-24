//! zod 4's schemas for Nest's Standard Schema pipe and serializer (M21,
//! [`crate::standard_schema`]): what `schema['~standard'].validate(value)` of zod 4.6
//! does for the builders the frontend reads (`frontend/lib/packages/zod.mjs`), with the
//! messages of zod's default (`en`) locale.
//!
//! The parts of zod 4.6.7 (`v4/core/schemas.js`, `checks.js`, `util.js`,
//! `locales/en.js`) this follows:
//!
//! - a schema's `run` parses, then runs its checks in order: a check without a `when`
//!   is skipped once an issue that does not `continue` was raised (the payload is
//!   aborted); a length check (`.min()`/`.max()` of a string or an array) has a `when`
//!   instead: it runs unless an issue explicitly stopped (`continue: false`) and the
//!   value is not nullish and has a `length`, whatever the value is;
//! - `z.object()` (`$ZodObjectJIT`'s compiled parser, which a synchronous `validate`
//!   uses) reads each key of its shape in order with `key in input` / `input[key]`,
//!   prefixes the key to the issues of its value, and builds a new object with the keys
//!   present (unknown keys are dropped: the default `strip`); an absent key of an
//!   `.optional()` schema is skipped with its issues;
//! - `z.array()` checks a leading `.max()` before parsing its items (`capSize`): an
//!   array longer than it gets only that issue;
//! - `.int()` is a check of the format `safeint`: a non-integer raises an
//!   `invalid_type` issue that stops the checks after it, an unsafe integer a
//!   `too_big`/`too_small` one against `Number.MAX_SAFE_INTEGER`.

use crate::{
    exception::Thrown,
    js::{self, JsString, Value},
    standard_schema::{self, Issue, Segment, Validation},
};

/// A zod schema the frontend read.
#[derive(Debug, Clone, PartialEq)]
pub enum Schema {
    /// `z.string()` with its checks (`.min(n)`, `.max(n)`: [`Check::MinLength`],
    /// [`Check::MaxLength`]).
    String(Vec<Check>),
    /// `z.number()` with its checks (`.int()`, `.min(n)`, `.max(n)`).
    Number(Vec<Check>),
    /// `z.boolean()`
    Boolean,
    /// `z.object({ ... })`: the shape's keys in order.
    Object(Vec<(JsString, Schema)>),
    /// `z.array(element)` with its checks.
    Array(Box<Schema>, Vec<Check>),
    /// `z.enum(['a', 'b'])`
    Enum(Vec<JsString>),
    /// `z.literal(value)`
    Literal(Literal),
    /// `.optional()`
    Optional(Box<Schema>),
    /// `.nullable()`
    Nullable(Box<Schema>),
}

/// The value of `z.literal()`.
#[derive(Debug, Clone, PartialEq)]
pub enum Literal {
    String(JsString),
    Number(f64),
    Bool(bool),
    Null,
}

impl Literal {
    fn matches(&self, value: &Value) -> bool {
        match (self, value) {
            (Literal::String(a), Value::String(b)) => a == b,
            (Literal::Number(a), Value::Number(b)) => a == b,
            (Literal::Bool(a), Value::Bool(b)) => a == b,
            (Literal::Null, Value::Null) => true,
            _ => false,
        }
    }

    /// `util.stringifyPrimitive(value)`
    fn stringify(&self) -> JsString {
        match self {
            Literal::String(text) => {
                let mut out = JsString::from("\"");
                out.push_js(text);
                out.push_str("\"");
                out
            }
            Literal::Number(n) => JsString::from(js::number::to_string(*n).as_str()),
            Literal::Bool(b) => JsString::from(if *b { "true" } else { "false" }),
            Literal::Null => JsString::from("null"),
        }
    }
}

/// A check, in the order the schema's methods added it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Check {
    /// `.int()`: the number format `safeint`.
    Int,
    /// `.min(n)` of a number (`gte`).
    Gte(f64),
    /// `.max(n)` of a number (`lte`).
    Lte(f64),
    /// `.min(n)` of a string or an array (`minLength`).
    MinLength(f64),
    /// `.max(n)` of a string or an array (`maxLength`).
    MaxLength(f64),
}

impl Check {
    /// Whether the check has a `when` (the length checks: `_whenHasLength`).
    fn has_when(self) -> bool {
        matches!(self, Check::MinLength(_) | Check::MaxLength(_))
    }
}

/// A path segment of a zod issue: a key or an array index.
#[derive(Debug, Clone)]
enum Key {
    Name(JsString),
    Index(usize),
}

/// What an issue says, for the locale's message.
#[derive(Debug, Clone)]
enum Code {
    /// `invalid_type`: what was expected and the input.
    InvalidType {
        expected: &'static str,
        input: Value,
    },
    /// `too_big`: `origin`, `maximum`
    TooBig { origin: &'static str, limit: f64 },
    /// `too_small`: `origin`, `minimum`
    TooSmall { origin: &'static str, limit: f64 },
    /// `invalid_value`: the values of a literal or an enum.
    InvalidValue { values: Vec<JsString> },
}

#[derive(Debug, Clone)]
struct RawIssue {
    code: Code,
    path: Vec<Key>,
    /// `continue`: `Some(true)` lets later checks run, `Some(false)` stops even the
    /// length checks, `None` (a schema's own issue) stops the others.
    proceed: Option<bool>,
}

struct Payload {
    value: Value,
    issues: Vec<RawIssue>,
}

impl Payload {
    fn new(value: Value) -> Payload {
        Payload {
            value,
            issues: Vec::new(),
        }
    }

    fn push(&mut self, code: Code, proceed: Option<bool>) {
        self.issues.push(RawIssue {
            code,
            path: Vec::new(),
            proceed,
        });
    }

    /// `util.aborted(payload)`
    fn aborted(&self) -> bool {
        self.issues.iter().any(|i| i.proceed != Some(true))
    }

    /// `util.explicitlyAborted(payload)`
    fn explicitly_aborted(&self) -> bool {
        self.issues.iter().any(|i| i.proceed == Some(false))
    }
}

impl Schema {
    /// `schema['~standard'].validate(value)`
    pub fn validate(&self, value: &Value) -> Result<Validation, Thrown> {
        let payload = self.run(Payload::new(value.clone()))?;
        if payload.issues.is_empty() {
            return Ok(Validation::Valid(payload.value));
        }
        let issues = payload
            .issues
            .iter()
            .map(|issue| {
                Ok(Issue {
                    message: message(&issue.code)?,
                    path: issue
                        .path
                        .iter()
                        .map(|key| {
                            Segment::Plain(match key {
                                Key::Name(name) => name.clone(),
                                Key::Index(i) => JsString::from(i.to_string().as_str()),
                            })
                        })
                        .collect(),
                })
            })
            .collect::<Result<Vec<_>, Thrown>>()?;
        Ok(Validation::Invalid(issues))
    }

    /// Whether an absent key of an object may be left out (`optin`/`optout`
    /// `"optional"`).
    fn optional(&self) -> bool {
        match self {
            Schema::Optional(_) => true,
            Schema::Nullable(inner) => inner.optional(),
            _ => false,
        }
    }

    /// `inst._zod.run(payload, ctx)`
    fn run(&self, mut payload: Payload) -> Result<Payload, Thrown> {
        match self {
            Schema::Optional(inner) => {
                if matches!(payload.value, Value::Undefined) {
                    return Ok(payload);
                }
                inner.run(payload)
            }
            Schema::Nullable(inner) => {
                if matches!(payload.value, Value::Null) {
                    return Ok(payload);
                }
                inner.run(payload)
            }
            Schema::String(checks) => {
                if !matches!(payload.value, Value::String(_)) {
                    let input = payload.value.clone();
                    payload.push(
                        Code::InvalidType {
                            expected: "string",
                            input,
                        },
                        None,
                    );
                }
                run_checks(payload, checks)
            }
            Schema::Number(checks) => {
                if !matches!(payload.value, Value::Number(n) if n.is_finite()) {
                    let input = payload.value.clone();
                    payload.push(
                        Code::InvalidType {
                            expected: "number",
                            input,
                        },
                        None,
                    );
                }
                run_checks(payload, checks)
            }
            Schema::Boolean => {
                if !matches!(payload.value, Value::Bool(_)) {
                    let input = payload.value.clone();
                    payload.push(
                        Code::InvalidType {
                            expected: "boolean",
                            input,
                        },
                        None,
                    );
                }
                Ok(payload)
            }
            Schema::Enum(values) => {
                let found = matches!(&payload.value, Value::String(s) if values.contains(s));
                if !found {
                    payload.push(
                        Code::InvalidValue {
                            values: values
                                .iter()
                                .map(|v| Literal::String(v.clone()).stringify())
                                .collect(),
                        },
                        None,
                    );
                }
                Ok(payload)
            }
            Schema::Literal(literal) => {
                if !literal.matches(&payload.value) {
                    payload.push(
                        Code::InvalidValue {
                            values: vec![literal.stringify()],
                        },
                        None,
                    );
                }
                Ok(payload)
            }
            Schema::Object(shape) => object(shape, payload),
            Schema::Array(element, checks) => {
                // `capSize`: the leading length checks with a maximum, before parsing.
                if let Value::Array(items) = &payload.value {
                    let size = items.borrow().len() as f64;
                    let caps: Vec<f64> = checks
                        .iter()
                        .take_while(|c| c.has_when())
                        .filter_map(|c| match c {
                            Check::MaxLength(max) if *max >= 0.0 => Some(*max),
                            _ => None,
                        })
                        .collect();
                    let cap = caps.iter().copied().fold(f64::INFINITY, f64::min);
                    if !caps.is_empty() && size > cap {
                        for &max in &caps {
                            if size > max {
                                let start = payload.issues.len();
                                check(Check::MaxLength(max), &mut payload)?;
                                payload.issues[start].proceed = Some(false);
                                return Ok(payload);
                            }
                        }
                    }
                }
                let payload = array(element, payload)?;
                run_checks(payload, checks)
            }
        }
    }
}

/// `$ZodObjectJIT`'s parser.
fn object(shape: &[(JsString, Schema)], mut payload: Payload) -> Result<Payload, Thrown> {
    let input = payload.value.clone();
    if !is_object(&input) {
        payload.push(
            Code::InvalidType {
                expected: "object",
                input,
            },
            None,
        );
        return Ok(payload);
    }
    let mut out = js::Object::new();
    for (key, schema) in shape {
        let read = standard_schema::property(&input, key)?;
        let present = read.is_some();
        let result = schema.run(Payload::new(read.unwrap_or(Value::Undefined)))?;
        let prefix = |payload: &mut Payload, issues: Vec<RawIssue>| {
            for mut issue in issues {
                issue.path.insert(0, Key::Name(key.clone()));
                payload.issues.push(issue);
            }
        };
        if schema.optional() {
            if result.issues.is_empty() || present {
                if !result.issues.is_empty() {
                    prefix(&mut payload, result.issues);
                }
                if present {
                    out.set(key.clone(), result.value);
                }
            }
        } else {
            let failed = !result.issues.is_empty();
            if failed {
                prefix(&mut payload, result.issues);
            }
            if !present && !failed {
                payload.issues.push(RawIssue {
                    code: Code::InvalidType {
                        expected: "nonoptional",
                        input: Value::Undefined,
                    },
                    path: vec![Key::Name(key.clone())],
                    proceed: None,
                });
            }
            if present {
                out.set(key.clone(), result.value);
            }
        }
    }
    payload.value = Value::from_object(out);
    Ok(payload)
}

/// `$ZodArray`'s parser.
fn array(element: &Schema, mut payload: Payload) -> Result<Payload, Thrown> {
    let Value::Array(items) = &payload.value else {
        let input = payload.value.clone();
        payload.push(
            Code::InvalidType {
                expected: "array",
                input,
            },
            None,
        );
        return Ok(payload);
    };
    let items: Vec<Value> = items.borrow().clone();
    let mut out = Vec::with_capacity(items.len());
    for (i, item) in items.into_iter().enumerate() {
        let result = element.run(Payload::new(item))?;
        for mut issue in result.issues {
            issue.path.insert(0, Key::Index(i));
            payload.issues.push(issue);
        }
        out.push(result.value);
    }
    payload.value = Value::array(out);
    Ok(payload)
}

/// `runChecks(payload, checks)`
fn run_checks(mut payload: Payload, checks: &[Check]) -> Result<Payload, Thrown> {
    let mut aborted = payload.aborted();
    for &c in checks {
        if c.has_when() {
            if payload.explicitly_aborted() || !has_length(&payload.value)? {
                continue;
            }
        } else if aborted {
            continue;
        }
        let start = payload.issues.len();
        check(c, &mut payload)?;
        if !aborted {
            aborted = payload.issues[start..]
                .iter()
                .any(|i| i.proceed != Some(true));
        }
    }
    Ok(payload)
}

/// `_whenHasLength`: `!nullish(value) && value.length !== undefined`.
fn has_length(value: &Value) -> Result<bool, Thrown> {
    Ok(!value.is_nullish() && !matches!(length_of(value)?, Value::Undefined))
}

/// `value.length`
fn length_of(value: &Value) -> Result<Value, Thrown> {
    Ok(match value {
        Value::String(s) => Value::Number(s.len() as f64),
        Value::Array(_) | Value::Object(_) => {
            if standard_schema::is_function(value) {
                return Err(Thrown::unsupported(
                    "a function's `length` in a zod length check".to_owned(),
                ));
            }
            standard_schema::property(value, &JsString::from("length"))?.unwrap_or(Value::Undefined)
        }
        _ => Value::Undefined,
    })
}

/// `util.getLengthableOrigin(input)`
fn lengthable_origin(value: &Value) -> &'static str {
    match value {
        Value::Array(_) => "array",
        Value::String(_) => "string",
        _ => "unknown",
    }
}

/// Runs one check on the payload.
// `!(input >= limit)`: NaN fails every bound, as in zod.
#[allow(clippy::neg_cmp_op_on_partial_ord)]
fn check(c: Check, payload: &mut Payload) -> Result<(), Thrown> {
    match c {
        Check::Int => {
            let Value::Number(input) = payload.value else {
                return Ok(());
            };
            if input.fract() != 0.0 || !input.is_finite() {
                payload.push(
                    Code::InvalidType {
                        expected: "int",
                        input: Value::Number(input),
                    },
                    Some(false),
                );
                return Ok(());
            }
            const MAX_SAFE: f64 = 9_007_199_254_740_991.0;
            if input.abs() > MAX_SAFE {
                let code = if input > 0.0 {
                    Code::TooBig {
                        origin: "int",
                        limit: MAX_SAFE,
                    }
                } else {
                    Code::TooSmall {
                        origin: "int",
                        limit: -MAX_SAFE,
                    }
                };
                payload.push(code, Some(true));
            }
        }
        Check::Gte(limit) => {
            let Value::Number(input) = payload.value else {
                return Ok(());
            };
            if !(input >= limit) {
                payload.push(
                    Code::TooSmall {
                        origin: "number",
                        limit,
                    },
                    Some(true),
                );
            }
        }
        Check::Lte(limit) => {
            let Value::Number(input) = payload.value else {
                return Ok(());
            };
            if !(input <= limit) {
                payload.push(
                    Code::TooBig {
                        origin: "number",
                        limit,
                    },
                    Some(true),
                );
            }
        }
        Check::MinLength(limit) => {
            let input = payload.value.clone();
            let units = length_of(&input)?;
            // Code points only where they can decide it.
            let length = match (&input, &units) {
                (Value::String(s), Value::Number(n)) if *n >= limit && *n < limit * 2.0 => {
                    Value::Number(standard_schema::code_point_length(s) as f64)
                }
                _ => units,
            };
            if !js::ge(&length, &Value::Number(limit))?.truthy() {
                payload.push(
                    Code::TooSmall {
                        origin: lengthable_origin(&input),
                        limit,
                    },
                    Some(true),
                );
            }
        }
        Check::MaxLength(limit) => {
            let input = payload.value.clone();
            let units = length_of(&input)?;
            let length = match (&input, &units) {
                (Value::String(s), Value::Number(n)) if *n > limit => {
                    Value::Number(standard_schema::code_point_length(s) as f64)
                }
                _ => units,
            };
            if !js::le(&length, &Value::Number(limit))?.truthy() {
                payload.push(
                    Code::TooBig {
                        origin: lengthable_origin(&input),
                        limit,
                    },
                    Some(true),
                );
            }
        }
    }
    Ok(())
}

/// `util.isObject(value)`: an object that is not null, an array or a function.
fn is_object(value: &Value) -> bool {
    match value {
        Value::Object(_) => !standard_schema::is_function(value),
        Value::Promise(_) | Value::Observable(_) => true,
        _ => false,
    }
}

/// `util.parsedType(input)` as the locale names it (`getTypeName`): `NaN`, `Infinity`
/// for numbers that are not finite.
fn received(input: &Value) -> Result<String, Thrown> {
    Ok(match input {
        Value::Undefined => "undefined".to_owned(),
        Value::Null => "null".to_owned(),
        Value::Bool(_) => "boolean".to_owned(),
        Value::String(_) => "string".to_owned(),
        Value::Number(n) if n.is_nan() => "NaN".to_owned(),
        Value::Number(n) if n.is_infinite() => js::number::to_string(*n),
        Value::Number(_) => "number".to_owned(),
        Value::Array(_) => "array".to_owned(),
        _ if standard_schema::is_function(input) => "function".to_owned(),
        _ => match standard_schema::constructor_name(input)? {
            Some(name) if name != "Object" => name,
            _ => "object".to_owned(),
        },
    })
}

/// The `en` locale's message (`locales/en.js`).
fn message(code: &Code) -> Result<JsString, Thrown> {
    let sizing = |origin: &str| match origin {
        "string" => Some("characters"),
        "array" => Some("items"),
        _ => None,
    };
    let number = |n: f64| js::number::to_string(n);
    let text = match code {
        Code::InvalidType { expected, input } => {
            format!(
                "Invalid input: expected {expected}, received {}",
                received(input)?
            )
        }
        Code::TooBig { origin, limit } => match sizing(origin) {
            Some(unit) => format!(
                "Too big: expected {origin} to have <={} {unit}",
                number(*limit)
            ),
            None => format!("Too big: expected {origin} to be <={}", number(*limit)),
        },
        Code::TooSmall { origin, limit } => match sizing(origin) {
            Some(unit) => format!(
                "Too small: expected {origin} to have >={} {unit}",
                number(*limit)
            ),
            None => format!("Too small: expected {origin} to be >={}", number(*limit)),
        },
        Code::InvalidValue { values } => {
            let mut out = JsString::from(if values.len() == 1 {
                "Invalid input: expected "
            } else {
                "Invalid option: expected one of "
            });
            for (i, value) in values.iter().enumerate() {
                if i > 0 {
                    out.push_str("|");
                }
                out.push_js(value);
            }
            return Ok(out);
        }
    };
    Ok(JsString::from(text.as_str()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::js::json;

    fn cat() -> Schema {
        Schema::Object(vec![
            (JsString::from("name"), Schema::String(vec![])),
            (JsString::from("age"), Schema::Number(vec![Check::Int])),
            (JsString::from("breed"), Schema::String(vec![])),
        ])
    }

    fn run(schema: &Schema, body: &str) -> String {
        let _realm = crate::realm::enter();
        let value = json::parse(&JsString::from(body)).unwrap();
        match schema.validate(&value).unwrap() {
            Validation::Valid(value) => json::stringify(&value).unwrap().unwrap().to_string_lossy(),
            Validation::Invalid(issues) => standard_schema::format_issue_messages(&issues, 1e6)
                .iter()
                .map(|m| m.to_string_lossy())
                .collect::<Vec<_>>()
                .join(" | "),
        }
    }

    #[test]
    fn objects_strip_unknown_keys_and_report_every_issue() {
        assert_eq!(
            run(&cat(), r#"{"extra":1,"breed":"x","age":3,"name":"Tom"}"#),
            r#"{"name":"Tom","age":3,"breed":"x"}"#
        );
        assert_eq!(
            run(&cat(), r#"{"age":1.5,"breed":null}"#),
            "name: Invalid input: expected string, received undefined | age: Invalid input: expected int, received number | breed: Invalid input: expected string, received null"
        );
        assert_eq!(
            run(&cat(), "[]"),
            "Invalid input: expected object, received array"
        );
        assert_eq!(
            run(&cat(), r#"{"name":"a","breed":"b","age":1e300}"#),
            "age: Too big: expected int to be <=9007199254740991"
        );
    }

    #[test]
    fn length_checks_run_on_anything_with_a_length() {
        let schema = Schema::String(vec![Check::MinLength(3.0)]);
        assert_eq!(
            run(&schema, "[1]"),
            "Invalid input: expected string, received array | Too small: expected array to have >=3 items"
        );
        assert_eq!(
            run(&schema, r#"{"length":"x"}"#),
            "Invalid input: expected string, received object | Too small: expected unknown to be >=3"
        );
        let list = Schema::Array(
            Box::new(Schema::Number(vec![])),
            vec![Check::MaxLength(1.0)],
        );
        assert_eq!(
            run(&list, r#"["a","b"]"#),
            "Too big: expected array to have <=1 items"
        );
    }
}
