//! valibot 1's schemas for Nest's Standard Schema pipe and serializer (M21,
//! [`crate::standard_schema`]): what `schema['~standard'].validate(value)` of valibot
//! 1.5 does for the builders the frontend reads (`frontend/lib/packages/valibot.mjs`):
//! `v.object()`, `v.string()`, `v.number()` and `v.pipe(schema, v.transform(fn))`, with
//! valibot's own messages (`_addIssue`, no global configuration).
//!
//! - `v.object()` takes any object, an array too (`input && typeof input === 'object'`),
//!   reads each entry's key in order (`key in input`), builds a new object of the keys
//!   present, and reports an absent key as `Invalid key: Expected "<key>" but received
//!   undefined`; a value's issues get the entry's path item (`{ type: 'object', key, ...
//!   }`) in front;
//! - `v.number()` takes any number but `NaN` (`Infinity` too);
//! - `v.pipe()` runs its schema, then its actions while there are no issues: a
//!   `v.transform(fn)` replaces the value with `fn(value)`;
//! - `received` is `_stringify(input)`: a string in double quotes as it is, a number or
//!   boolean as `${input}`, an object by its prototype's constructor name (`Object`,
//!   `Array`, a class's name), `null`, or the `typeof`.

use crate::{
    exception::Thrown,
    js::{self, JsString, Value},
    standard_schema::{self, Issue, Segment, Validation},
};

/// A valibot schema the frontend read.
#[derive(Debug, Clone)]
pub enum Schema {
    /// `v.string()`
    String,
    /// `v.number()`
    Number,
    /// `v.object({ ... })`: the entries in order.
    Object(Vec<(JsString, Schema)>),
    /// `v.pipe(schema, ...actions)`
    Pipe(Box<Schema>, Vec<Action>),
}

/// An action of `v.pipe()`.
#[derive(Debug, Clone)]
pub enum Action {
    /// `v.transform(fn)`: `fn` is code of the application.
    Transform(js::Function),
}

struct Dataset {
    value: Value,
    issues: Vec<Issue>,
}

impl Schema {
    /// `schema['~standard'].validate(value)`: the dataset (`{ typed, value, issues }`),
    /// of which Nest reads `issues` and `value`.
    pub fn validate(&self, value: &Value) -> Result<Validation, Thrown> {
        let dataset = self.run(value.clone())?;
        Ok(if dataset.issues.is_empty() {
            Validation::Valid(dataset.value)
        } else {
            Validation::Invalid(dataset.issues)
        })
    }

    /// `schema['~run']({ value }, config)`
    fn run(&self, value: Value) -> Result<Dataset, Thrown> {
        let mut dataset = Dataset {
            value,
            issues: Vec::new(),
        };
        match self {
            Schema::String => {
                if !matches!(dataset.value, Value::String(_)) {
                    let issue = type_issue("string", &dataset.value)?;
                    dataset.issues.push(issue);
                }
            }
            Schema::Number => {
                if !matches!(dataset.value, Value::Number(n) if !n.is_nan()) {
                    let issue = type_issue("number", &dataset.value)?;
                    dataset.issues.push(issue);
                }
            }
            Schema::Object(entries) => {
                let input = dataset.value.clone();
                if !is_object(&input) {
                    let issue = type_issue("Object", &input)?;
                    dataset.issues.push(issue);
                    return Ok(dataset);
                }
                let mut out = js::Object::new();
                for (key, schema) in entries {
                    match standard_schema::property(&input, key)? {
                        Some(value) => {
                            let result = schema.run(value)?;
                            for mut issue in result.issues {
                                issue.path.insert(0, Segment::Item(key.clone()));
                                dataset.issues.push(issue);
                            }
                            out.set(key.clone(), result.value);
                        }
                        None => {
                            let mut message = JsString::from("Invalid key: Expected \"");
                            message.push_js(key);
                            message.push_str("\" but received undefined");
                            dataset.issues.push(Issue {
                                message,
                                path: vec![Segment::Item(key.clone())],
                            });
                        }
                    }
                }
                dataset.value = Value::from_object(out);
            }
            Schema::Pipe(schema, actions) => {
                dataset = schema.run(dataset.value)?;
                for action in actions {
                    if !dataset.issues.is_empty() {
                        break;
                    }
                    match action {
                        Action::Transform(function) => {
                            dataset.value = function.call(vec![dataset.value])?;
                        }
                    }
                }
            }
        }
        Ok(dataset)
    }
}

/// `input && typeof input === 'object'`
fn is_object(value: &Value) -> bool {
    match value {
        Value::Array(_) | Value::Promise(_) | Value::Observable(_) => true,
        Value::Object(_) => !standard_schema::is_function(value),
        _ => false,
    }
}

/// `_addIssue(this, 'type', dataset, config)`: `Invalid type: Expected <expects> but
/// received <_stringify(input)>`.
fn type_issue(expects: &str, input: &Value) -> Result<Issue, Thrown> {
    let mut message = JsString::from("Invalid type: Expected ");
    message.push_str(expects);
    message.push_str(" but received ");
    message.push_js(&stringify(input)?);
    Ok(Issue {
        message,
        path: Vec::new(),
    })
}

/// `_stringify(input)`
fn stringify(input: &Value) -> Result<JsString, Thrown> {
    Ok(match input {
        Value::String(text) => {
            let mut out = JsString::from("\"");
            out.push_js(text);
            out.push_str("\"");
            out
        }
        Value::Number(n) => JsString::from(js::number::to_string(*n).as_str()),
        Value::Bool(b) => JsString::from(if *b { "true" } else { "false" }),
        Value::Undefined => JsString::from("undefined"),
        Value::Null => JsString::from("null"),
        _ => JsString::from(
            standard_schema::constructor_name(input)?
                .unwrap_or_else(|| "null".to_owned())
                .as_str(),
        ),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::js::json;

    fn user() -> Schema {
        Schema::Object(vec![
            (JsString::from("id"), Schema::Number),
            (JsString::from("name"), Schema::String),
            (
                JsString::from("role"),
                Schema::Object(vec![(JsString::from("name"), Schema::String)]),
            ),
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
    fn objects_report_absent_keys_and_take_arrays() {
        assert_eq!(
            run(
                &user(),
                r#"{"x":1,"role":{"name":"a","y":2},"name":"n","id":1}"#
            ),
            r#"{"id":1,"name":"n","role":{"name":"a"}}"#
        );
        assert_eq!(
            run(&user(), r#"{"id":"1","role":[]}"#),
            "id: Invalid type: Expected number but received \"1\" | name: Invalid key: Expected \"name\" but received undefined | role.name: Invalid key: Expected \"name\" but received undefined"
        );
        assert_eq!(
            run(&user(), "null"),
            "Invalid type: Expected Object but received null"
        );
        assert_eq!(
            run(&user(), r#"{"id":1,"name":{},"role":{"name":[1]}}"#),
            "name: Invalid type: Expected string but received Object | role.name: Invalid type: Expected string but received Array"
        );
    }

    #[test]
    fn a_pipe_transforms_only_valid_values() {
        let schema = Schema::Pipe(
            Box::new(Schema::Number),
            vec![Action::Transform(js::Function::new(|args| {
                Ok(Value::Number(args[0].to_number()? * 2.0))
            }))],
        );
        assert_eq!(run(&schema, "21"), "42");
        assert_eq!(
            run(&schema, "true"),
            "Invalid type: Expected number but received true"
        );
    }
}
