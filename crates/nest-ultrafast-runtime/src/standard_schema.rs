//! Nest's Standard Schema support (M21): `StandardSchemaValidationPipe` (the `schema`
//! option of `@Body()`, `@Query()` and `@Param()`) and
//! `StandardSchemaSerializerInterceptor` (`@SerializeOptions({ schema })`), as
//! `@nestjs/common` 12 writes them, over the schemas of the two validation libraries the
//! runtime ports: zod 4 ([`crate::packages::zod`]) and valibot 1
//! ([`crate::packages::valibot`]).
//!
//! The frontend reads each schema at build time from its top-level initializer as a
//! static tree (only the builders each port has), so `schema['~standard'].validate(value)`
//! is [`Schema::validate`]: the value, or the issues with their messages and paths.
//!
//! The pipe (`transform(value, metadata)`, an `async` method):
//!
//! ```js
//! const schema = metadata.schema;
//! if (!schema || !this.toValidate(metadata)) return value;   // custom decorators
//! this.stripProtoKeys(value);
//! const result = await schema['~standard'].validate(value, this.validateOptions);
//! if (result.issues) throw this.exceptionFactory(result.issues);
//! return this.isTransformEnabled ? result.value : value;
//! ```
//!
//! with `HttpErrorByCode[errorHttpStatusCode](messages)` as the default exception,
//! each message `path.join('.') + ': ' + issue.message` (an object segment printed by
//! its `key` since 12.1.0), cut at `maxErrorMessagesLength` characters since 12.5.0
//! ([`crate::releases::Releases`] V1, V2).
//!
//! The interceptor maps the handler's value: a non-null object (an array item by item)
//! becomes the `value` of the schema's result, and issues become a plain
//! `Error('Serialization failed: ' + messages.join(', '))`, which Nest answers with a
//! 500 and logs. The schema is the handler's `@SerializeOptions()`, else the class's,
//! else the interceptor's own (`new StandardSchemaSerializerInterceptor(reflector,
//! { schema })`). Since 12.7.0 an array's items are serialized one at a time up to the
//! first that fails and the error's messages are cut like the pipe's (V3); before, every
//! item at once (`Promise.all`: every transform runs, the first failing item's error
//! wins).

use std::sync::Arc;

use crate::{
    Outcome,
    exception::Thrown,
    js::{self, JsString, Value},
    packages::{valibot, zod},
    pipeline::{self, ArgumentMetadata, Interceptor, ParamType, Pipe},
};

/// A schema of one of the ported libraries.
#[derive(Debug)]
pub enum Schema {
    Zod(zod::Schema),
    Valibot(valibot::Schema),
}

/// A segment of an issue's path as Nest's pipe sees it.
#[derive(Debug, Clone, PartialEq)]
pub enum Segment {
    /// A string or a number (zod): printed as `String(segment)`.
    Plain(JsString),
    /// An object with a `key` (valibot's path items): printed by its key since
    /// `@nestjs/common` 12.1.0, as `[object Object]` before.
    Item(JsString),
}

/// One issue of a failed validation: its message and its path.
#[derive(Debug, Clone, PartialEq)]
pub struct Issue {
    pub message: JsString,
    pub path: Vec<Segment>,
}

/// What `schema['~standard'].validate(value)` returns.
#[derive(Debug)]
pub enum Validation {
    /// `{ value }`
    Valid(Value),
    /// `{ issues }` (non-empty)
    Invalid(Vec<Issue>),
}

impl Schema {
    /// `schema['~standard'].validate(value)`: both libraries answer synchronously for the
    /// schemas the frontend accepts.
    pub fn validate(&self, value: &Value) -> Result<Validation, Thrown> {
        match self {
            Schema::Zod(schema) => schema.validate(value),
            Schema::Valibot(schema) => schema.validate(value),
        }
    }
}

/// `OMITTED_ERRORS_MESSAGE`
pub const OMITTED_ERRORS_MESSAGE: &str = "Further validation errors were omitted";

/// `DEFAULT_MAX_ERROR_MESSAGES_LENGTH`
pub const DEFAULT_MAX_ERROR_MESSAGES_LENGTH: f64 = 1_000_000.0;

/// `new StandardSchemaValidationPipe(options)`: what the frontend read (the class alone
/// or `new X()` give the defaults).
#[derive(Clone, Copy, Debug)]
pub struct PipeOptions {
    /// `transform` (default `true`)
    pub transform: bool,
    /// `validateCustomDecorators` (default `false`)
    pub validate_custom_decorators: bool,
    /// `errorHttpStatusCode` (default 400) and the default description of its
    /// `HttpErrorByCode` class.
    pub status: u16,
    pub error: &'static str,
    /// `resolveMaxErrorMessagesLength(maxErrorMessagesLength)`: 1,000,000 when not
    /// given; 0 and `Infinity` are kept.
    pub max_error_messages_length: f64,
}

impl Default for PipeOptions {
    fn default() -> Self {
        PipeOptions {
            transform: true,
            validate_custom_decorators: false,
            status: 400,
            error: "Bad Request",
            max_error_messages_length: DEFAULT_MAX_ERROR_MESSAGES_LENGTH,
        }
    }
}

/// `String(segment)` of one path segment, as the installed release prints it.
fn segment_text(segment: &Segment) -> JsString {
    match segment {
        Segment::Plain(text) => text.clone(),
        Segment::Item(key) if crate::releases::get().schema_path_keys => key.clone(),
        Segment::Item(_) => JsString::from("[object Object]"),
    }
}

/// `formatIssueMessages(issues)` of the pipe: `path: message` (the message alone for an
/// empty path), cut at `max` characters since `@nestjs/common` 12.5.0.
pub fn format_issue_messages(issues: &[Issue], max: f64) -> Vec<JsString> {
    let cut = crate::releases::get().schema_messages_cut;
    let mut messages = Vec::new();
    let mut remaining = max;
    for issue in issues {
        if cut && remaining <= 0.0 {
            messages.push(JsString::from(OMITTED_ERRORS_MESSAGE));
            break;
        }
        let message = if issue.path.is_empty() {
            issue.message.clone()
        } else {
            let mut text = JsString::new();
            for (i, segment) in issue.path.iter().enumerate() {
                if i > 0 {
                    text.push_str(".");
                }
                text.push_js(&segment_text(segment));
            }
            text.push_str(": ");
            text.push_js(&issue.message);
            text
        };
        remaining -= message.len() as f64;
        messages.push(message);
    }
    messages
}

/// The pipe as a pipe of the pipeline.
pub fn validation_pipe(options: PipeOptions) -> Pipe {
    Arc::new(move |value, metadata: &ArgumentMetadata| {
        let schema = metadata.schema.clone();
        let custom = metadata.param_type == ParamType::Custom;
        Ok(js::async_fn(async move {
            let Some(schema) = schema else {
                return Ok(value);
            };
            // `toValidate(metadata)`
            if custom && !options.validate_custom_decorators {
                return Ok(value);
            }
            crate::validation::strip_proto_keys(&value, &mut Vec::new());
            let result = schema.validate(&value)?;
            // `await` of the result, which both libraries return synchronously here.
            js::await_value(Value::Undefined).await?;
            match result {
                Validation::Invalid(issues) => {
                    let messages =
                        format_issue_messages(&issues, options.max_error_messages_length)
                            .into_iter()
                            .map(Value::String)
                            .collect();
                    Err(Thrown::builtin(
                        options.status,
                        options.error,
                        &[Value::array(messages)],
                    ))
                }
                Validation::Valid(result) => Ok(if options.transform { result } else { value }),
            }
        }))
    })
}

/// The schemas a route's `StandardSchemaSerializerInterceptor` can read: the
/// interceptor's own default and the `@SerializeOptions({ schema })` of the handler and
/// of its class.
#[derive(Clone, Debug, Default)]
pub struct SerializerOptions {
    pub default: Option<Arc<Schema>>,
    pub handler: Option<Arc<Schema>>,
    pub class: Option<Arc<Schema>>,
}

impl SerializerOptions {
    /// `contextOptions?.schema ?? this.defaultOptions.schema`, with the context's options
    /// read key by key (handler, then class).
    fn schema(&self) -> Option<Arc<Schema>> {
        self.handler
            .clone()
            .or_else(|| self.class.clone())
            .or_else(|| self.default.clone())
    }
}

/// The interceptor as an interceptor of the pipeline.
pub fn serializer_interceptor(options: SerializerOptions) -> Interceptor {
    pipeline::interceptor(move |_context, next| {
        let schema = options.schema();
        let Value::Observable(source) = next.handle() else {
            return Err(js::TypeError("next.handle().pipe is not a function".to_owned()).into());
        };
        Ok(js::rx::Observable::value(move || {
            let promise = source.subscribe();
            let schema = schema.clone();
            js::async_fn(async move {
                let response = js::await_value(Value::Promise(promise)).await?;
                serialize(response, schema).await
            })
        }))
    })
}

/// `serialize(response, schema)`: a non-null object (not a function), an array item by
/// item; anything else as it is.
async fn serialize(response: Value, schema: Option<Arc<Schema>>) -> Outcome {
    let Some(schema) = schema else {
        return Ok(response);
    };
    if !is_object(&response) {
        return Ok(response);
    }
    let Value::Array(items) = &response else {
        return transform_to_plain(response, &schema).await;
    };
    let items: Vec<Value> = items.borrow().clone();
    if crate::releases::get().schema_items_in_turn {
        // `serializeItems`: one at a time, up to the first that fails.
        let mut serialized = Vec::with_capacity(items.len());
        for item in items {
            serialized.push(transform_to_plain(item, &schema).await?);
        }
        return Ok(Value::array(serialized));
    }
    // `Promise.all(response.map(item => this.transformToPlain(item, ...)))`: each item's
    // validation (and transform) runs before the first `await`, so all of them run; the
    // first failing item's error rejects.
    let mut results = Vec::with_capacity(items.len());
    for item in items {
        results.push(start_transform(item, &schema));
    }
    js::await_value(Value::Undefined).await?;
    let mut serialized = Vec::with_capacity(results.len());
    for result in results {
        serialized.push(result?);
    }
    Ok(Value::array(serialized))
}

/// `transformToPlain(plainOrClass, schema)`: a falsy value as it is, else the schema's
/// value or the serialization error.
async fn transform_to_plain(value: Value, schema: &Schema) -> Outcome {
    let result = start_transform(value, schema);
    js::await_value(Value::Undefined).await?;
    result
}

/// The synchronous part of `transformToPlain`: what its promise settles with.
fn start_transform(value: Value, schema: &Schema) -> Outcome {
    if !value.truthy() {
        return Ok(value);
    }
    match schema.validate(&value)? {
        Validation::Valid(value) => Ok(value),
        Validation::Invalid(issues) => Err(serialization_failed(&issues)),
    }
}

/// `new Error(`Serialization failed: ${messages.join(', ')}`)`, the messages cut at the
/// pipes' default length since `@nestjs/common` 12.7.0.
fn serialization_failed(issues: &[Issue]) -> Thrown {
    let cut = crate::releases::get().schema_items_in_turn;
    let mut text = JsString::from("Error: Serialization failed: ");
    let mut remaining = DEFAULT_MAX_ERROR_MESSAGES_LENGTH;
    for (i, issue) in issues.iter().enumerate() {
        if i > 0 {
            text.push_str(", ");
        }
        if cut && remaining <= 0.0 {
            text.push_str(OMITTED_ERRORS_MESSAGE);
            break;
        }
        remaining -= issue.message.len() as f64;
        text.push_js(&issue.message);
    }
    let printable = String::from_utf16(text.units());
    match printable {
        Ok(text) => Thrown::exact_error(text),
        // A lone surrogate (a received string valibot quotes) has no UTF-8 form.
        Err(_) => Thrown::error(text.to_string_lossy()),
    }
}

/// `isObject(value)` of `@nestjs/common`: `typeof value === 'object'` and not null.
fn is_object(value: &Value) -> bool {
    match value {
        Value::Array(_) => true,
        Value::Object(object) => object.borrow().function().is_none(),
        Value::Promise(_) | Value::Observable(_) => true,
        _ => false,
    }
}

/// `typeof value === 'function'`
pub(crate) fn is_function(value: &Value) -> bool {
    matches!(value, Value::Object(object) if object.borrow().function().is_some())
}

/// `key in input ? input[key] : <absent>` for an object a schema reads (`typeof input`
/// is `'object'`): own properties, an entity's getters, an array's indices and `length`.
/// The frontend refuses keys that `Object.prototype` or `Array.prototype` define. A
/// `Date`, `Map` or `Set` has no own properties, and a key its prototype defines is read
/// (`size`) or refused (a method); any other built-in object is refused.
pub(crate) fn property(input: &Value, key: &JsString) -> Result<Option<Value>, Thrown> {
    match input {
        Value::Array(items) => {
            let items = items.borrow();
            Ok(if key.eq_str("length") {
                Some(Value::Number(items.len() as f64))
            } else {
                key.array_index()
                    .and_then(|i| items.get(i as usize).cloned())
            })
        }
        Value::Object(object) => {
            let getter = {
                let object = object.borrow();
                if let Some(value) = object.get(key) {
                    return Ok(Some(value.clone()));
                }
                if object.is_plain() || object.has_null_prototype() {
                    return Ok(None);
                }
                match (object.class(), object.class_name()) {
                    (Some(class), _) => class.getter(&key.to_string_lossy()),
                    (None, Some(_)) => return Ok(None),
                    (None, None) if object.collection().is_some() => {
                        return match js::collections::property(&object, key).transpose()? {
                            Some(Value::Undefined) | None => Ok(None),
                            size => Ok(size),
                        };
                    }
                    (None, None)
                        if object.date_value().is_some()
                            && !DATE_NAMES.iter().any(|name| key.eq_str(name)) =>
                    {
                        return Ok(None);
                    }
                    (None, None) => {
                        return Err(Thrown::unsupported(format!(
                            "a schema reading `{key}` of {}",
                            describe(&object)
                        )));
                    }
                }
            };
            match getter {
                Some(getter) => Ok(Some(getter(input)?)),
                None => Ok(None),
            }
        }
        _ => Ok(None),
    }
}

/// `Object.getPrototypeOf(value)?.constructor?.name` of an object (valibot's
/// `_stringify`) or `value.constructor.name` (zod's `parsedType`): `Object`, `Array`, an
/// application class's name, or the built-in's.
pub(crate) fn constructor_name(value: &Value) -> Result<Option<String>, Thrown> {
    Ok(match value {
        Value::Array(_) => Some("Array".to_owned()),
        Value::Promise(_) => Some("Promise".to_owned()),
        Value::Observable(_) => Some("Observable".to_owned()),
        Value::Object(object) => {
            let object = object.borrow();
            if object.has_null_prototype() {
                None
            } else if object.is_plain() {
                Some("Object".to_owned())
            } else if object.function().is_some() {
                Some("Function".to_owned())
            } else if object.date_value().is_some() {
                Some("Date".to_owned())
            } else if let Some(name) = object.class_name() {
                Some(name.to_owned())
            } else if object.collection().is_some() {
                Some(if object.is_set() { "Set" } else { "Map" }.to_owned())
            } else {
                return Err(Thrown::unsupported(format!(
                    "a schema describing {}",
                    describe(&object)
                )));
            }
        }
        _ => None,
    })
}

/// What an object is, for a refusal. It takes the object its callers have borrowed, not
/// the [`Value`]: a second [`js::Shared::borrow`] of it would never return, and the
/// realm lock with it.
fn describe(object: &js::Object) -> String {
    match object.builtin_tag() {
        Some(tag) => format!("a `{tag}`"),
        None if object.date_value().is_some() => "a `Date`".to_owned(),
        None => "an object of a built-in class".to_owned(),
    }
}

/// What `Date.prototype` has besides `Object.prototype`'s names (Node 26;
/// `tests/zod.rs` compares them).
pub const DATE_NAMES: &[&str] = &[
    "getDate",
    "getDay",
    "getFullYear",
    "getHours",
    "getMilliseconds",
    "getMinutes",
    "getMonth",
    "getSeconds",
    "getTime",
    "getTimezoneOffset",
    "getUTCDate",
    "getUTCDay",
    "getUTCFullYear",
    "getUTCHours",
    "getUTCMilliseconds",
    "getUTCMinutes",
    "getUTCMonth",
    "getUTCSeconds",
    "getYear",
    "setDate",
    "setFullYear",
    "setHours",
    "setMilliseconds",
    "setMinutes",
    "setMonth",
    "setSeconds",
    "setTime",
    "setUTCDate",
    "setUTCFullYear",
    "setUTCHours",
    "setUTCMilliseconds",
    "setUTCMinutes",
    "setUTCMonth",
    "setUTCSeconds",
    "setYear",
    "toDateString",
    "toGMTString",
    "toISOString",
    "toJSON",
    "toLocaleDateString",
    "toLocaleTimeString",
    "toTemporalInstant",
    "toTimeString",
    "toUTCString",
];

/// Code points in `text`: a surrogate pair counts once, a lone surrogate as itself.
pub(crate) fn code_point_length(text: &JsString) -> usize {
    let units = text.units();
    let mut count = units.len();
    let mut i = 0;
    while i + 1 < units.len() {
        if (0xD800..=0xDBFF).contains(&units[i]) && (0xDC00..=0xDFFF).contains(&units[i + 1]) {
            count -= 1;
            i += 2;
        } else {
            i += 1;
        }
    }
    count
}

#[cfg(test)]
mod tests {
    use super::*;

    fn issue(message: &str, path: Vec<Segment>) -> Issue {
        Issue {
            message: JsString::from(message),
            path,
        }
    }

    #[test]
    fn messages_are_prefixed_with_their_path_and_cut() {
        let issues = vec![
            issue(
                "a",
                vec![
                    Segment::Plain(JsString::from("x")),
                    Segment::Plain(JsString::from("0")),
                ],
            ),
            issue("bb", vec![]),
            issue("c", vec![Segment::Item(JsString::from("k"))]),
        ];
        let text = |m: Vec<JsString>| m.iter().map(|m| m.to_string_lossy()).collect::<Vec<_>>();
        assert_eq!(
            text(format_issue_messages(
                &issues,
                DEFAULT_MAX_ERROR_MESSAGES_LENGTH
            )),
            ["x.0: a", "bb", "k: c"]
        );
        // 6 characters, then 4: the third is left out.
        assert_eq!(
            text(format_issue_messages(&issues, 8.0)),
            ["x.0: a", "bb", OMITTED_ERRORS_MESSAGE]
        );
        assert_eq!(
            text(format_issue_messages(&issues, 0.0)),
            [OMITTED_ERRORS_MESSAGE]
        );
        let old = crate::releases::Releases {
            schema_path_keys: false,
            schema_messages_cut: false,
            ..crate::releases::Releases::LATEST
        };
        crate::releases::with(old, || {
            assert_eq!(
                text(format_issue_messages(&issues, 0.0)),
                ["x.0: a", "bb", "[object Object]: c"]
            );
        });
    }

    /// What each library says of `value` under `{ <key>: number }`, with the key optional
    /// for zod when `optional`: the messages, `ok`, or the refusal.
    fn reads(value: Value, key: &'static str, optional: bool) -> [String; 2] {
        crate::realm::finishes(move || {
            let number = zod::Schema::Number(vec![]);
            let field = if optional {
                zod::Schema::Optional(Box::new(number))
            } else {
                number
            };
            let schemas = [
                Schema::Zod(zod::Schema::Object(vec![(key.into(), field)])),
                Schema::Valibot(valibot::Schema::Object(vec![(
                    key.into(),
                    valibot::Schema::Number,
                )])),
            ];
            schemas.map(|schema| match schema.validate(&value) {
                Ok(Validation::Valid(_)) => "ok".to_owned(),
                Ok(Validation::Invalid(issues)) => issues
                    .iter()
                    .map(|issue| issue.message.to_string_lossy())
                    .collect(),
                Err(thrown) => thrown.report(),
            })
        })
    }

    /// The refusals name the object while it is borrowed.
    #[test]
    fn built_in_objects_are_read_or_refused() {
        let missing = [
            "Invalid input: expected number, received undefined",
            "Invalid key: Expected \"a\" but received undefined",
        ];
        let collection = |set| Value::from_object(js::Object::new_collection(set));
        assert_eq!(reads(Value::date(0.0), "a", false), missing);
        assert_eq!(reads(Value::date(0.0), "a", true)[0], "ok");
        assert_eq!(reads(collection(false), "a", false), missing);
        assert_eq!(reads(collection(true), "a", false), missing);
        assert_eq!(reads(collection(false), "size", false), ["ok", "ok"]);
        for (value, key, what) in [
            (
                Value::date(0.0),
                "getTime",
                "a schema reading `getTime` of a `Date`",
            ),
            (
                collection(false),
                "get",
                "reading `get` of a `Map` as a value (V8 answers the built-in function)",
            ),
            (
                js::node::buffer(vec![1]),
                "a",
                "a schema reading `a` of an object of a built-in class",
            ),
        ] {
            for refusal in reads(value, key, false) {
                assert_eq!(
                    refusal,
                    format!("nest-ultrafast does not support {what} yet")
                );
            }
        }
        let named = crate::realm::finishes(|| {
            constructor_name(&js::node::buffer(vec![1]))
                .unwrap_err()
                .report()
        });
        assert_eq!(
            named,
            "nest-ultrafast does not support a schema describing an object of a built-in class yet"
        );
    }

    #[test]
    fn code_points_count_pairs_once() {
        let text = JsString::from_units(vec![0x61, 0xD83D, 0xDE00, 0xD800, 0x62]);
        assert_eq!(code_point_length(&text), 4);
    }
}
