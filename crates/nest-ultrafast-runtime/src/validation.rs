//! Nest's `ValidationPipe` with the class-validator decorators that translated DTO
//! classes may use.
//!
//! A DTO class is a [`Dto`]: its decorated properties in declaration order, each with
//! its rules in the order class-validator registers them (decorators apply bottom up).
//! [`validation_pipe`] is `ValidationPipe.transform` of `@nestjs/common` 12 (with
//! class-transformer 0.5 and class-validator 0.15): the same checks, the same
//! messages and the same order of messages, so a 400 body is byte for byte Nest's.

use std::{
    collections::HashSet,
    sync::{Arc, LazyLock},
};

use crate::{
    Outcome,
    exception::Thrown,
    js::{self, JsString, Object, Value, number},
    pipeline::{ArgumentMetadata, Metatype, ParamType, Pipe},
};

/// A class-validator decorator on a DTO property.
#[derive(Clone, Debug, PartialEq)]
pub enum Rule {
    IsString,
    IsInt,
    IsNumber,
    IsBoolean,
    IsNotEmpty,
    /// A conditional validation: no rule runs when the value is `null` or `undefined`.
    IsOptional,
    Min(f64),
    Max(f64),
    /// `Length(min, max?)`
    Length(f64, Option<f64>),
}

impl Rule {
    /// The key of the constraint in `ValidationError.constraints`.
    fn name(&self) -> &'static str {
        match self {
            Rule::IsString => "isString",
            Rule::IsInt => "isInt",
            Rule::IsNumber => "isNumber",
            Rule::IsBoolean => "isBoolean",
            Rule::IsNotEmpty => "isNotEmpty",
            Rule::IsOptional => "isOptional",
            Rule::Min(_) => "min",
            Rule::Max(_) => "max",
            Rule::Length(..) => "isLength",
        }
    }

    fn validate(&self, value: &Value) -> bool {
        match (self, value) {
            (Rule::IsString, Value::String(_)) | (Rule::IsBoolean, Value::Bool(_)) => true,
            (Rule::IsInt, Value::Number(n)) => n.is_finite() && n.trunc() == *n,
            (Rule::IsNumber, Value::Number(n)) => n.is_finite(),
            (Rule::IsNotEmpty, value) => {
                !(value.is_nullish() || matches!(value, Value::String(s) if s.is_empty()))
            }
            (Rule::Min(min), Value::Number(n)) => n >= min,
            (Rule::Max(max), Value::Number(n)) => n <= max,
            (Rule::Length(min, max), Value::String(s)) => is_length(s, *min, *max),
            _ => false,
        }
    }

    /// The default message, before `$property` and the constraints are replaced.
    fn message(&self, value: &Value) -> &'static str {
        match self {
            Rule::IsString => "$property must be a string",
            Rule::IsInt => "$property must be an integer number",
            Rule::IsNumber => "$property must be a number conforming to the specified constraints",
            Rule::IsBoolean => "$property must be a boolean value",
            Rule::IsNotEmpty => "$property should not be empty",
            Rule::IsOptional => "",
            Rule::Min(_) => "$property must not be less than $constraint1",
            Rule::Max(_) => "$property must not be greater than $constraint1",
            Rule::Length(min, max) => {
                // `args.value.length`: a string's or an array's, else `undefined`
                // (every comparison with it is false).
                let length = match value {
                    Value::String(s) => Some(s.len() as f64),
                    Value::Array(items) => Some(items.borrow().len() as f64),
                    _ => None,
                };
                if !value.truthy() || length.is_some_and(|l| l < *min) {
                    "$property must be longer than or equal to $constraint1 characters"
                } else if max.is_some_and(|max| length.is_some_and(|l| l > max)) {
                    "$property must be shorter than or equal to $constraint2 characters"
                } else {
                    "$property must be longer than or equal to $constraint1 and shorter than or equal to $constraint2 characters"
                }
            }
        }
    }

    fn constraints(&self) -> Vec<String> {
        let text = |n: f64| number::to_string(n);
        match self {
            Rule::Min(n) | Rule::Max(n) => vec![text(*n)],
            Rule::Length(min, max) => vec![text(*min), max.map_or("undefined".to_owned(), text)],
            // `IsNumber(options)` has `[options]`, which no default message uses.
            _ => Vec::new(),
        }
    }
}

/// validator.js `isLength(str, { min, max })`: UTF-16 length less one per surrogate
/// pair and one per variation selector that follows a character.
fn is_length(s: &JsString, min: f64, max: Option<f64>) -> bool {
    let units = s.units();
    let mut presentation = 0;
    let mut i = 0;
    // `str.match(/[^\uFE0F\uFE0E][\uFE0F\uFE0E]/g)`: non-overlapping, left to right.
    while i + 1 < units.len() {
        let selector = |u: u16| u == 0xFE0F || u == 0xFE0E;
        if !selector(units[i]) && selector(units[i + 1]) {
            presentation += 1;
            i += 2;
        } else {
            i += 1;
        }
    }
    let mut pairs = 0;
    let mut i = 0;
    while i + 1 < units.len() {
        if (0xD800..=0xDBFF).contains(&units[i]) && (0xDC00..=0xDFFF).contains(&units[i + 1]) {
            pairs += 1;
            i += 2;
        } else {
            i += 1;
        }
    }
    let len = (units.len() - presentation - pairs) as f64;
    len >= min && max.is_none_or(|max| len <= max)
}

/// A DTO class: its fields in declaration order, with their class-validator rules (in
/// class-validator's order; none for a field without decorators).
#[derive(Debug)]
pub struct Dto {
    pub name: &'static str,
    /// What `console.log` prints for the class, when its declaration alone says that.
    pub printed: Option<&'static str>,
    /// Whether the class defines its fields (`useDefineForClassFields`): `new Dto()` then
    /// has every field, as `undefined`, before any is assigned.
    pub define_fields: bool,
    pub properties: Vec<(&'static str, Vec<Rule>)>,
}

impl Dto {
    /// `new Dto()`, without its fields.
    fn instance(&self) -> Object {
        if self.is_function() {
            Object::of_function(js::Function::constructed())
        } else {
            Object::instance_of(self.name)
        }
    }

    /// Whether it is [`FUNCTION`].
    fn is_function(&self) -> bool {
        std::ptr::eq(self, &raw const **FUNCTION)
    }

    fn has_rules(&self) -> bool {
        self.properties.iter().any(|(_, rules)| !rules.is_empty())
    }

    fn validates(&self, property: &JsString) -> bool {
        self.properties
            .iter()
            .any(|(name, rules)| !rules.is_empty() && property.eq_str(name))
    }
}

/// The metatype `Function`, which TypeScript writes for a class imported with `import type`:
/// the pipe makes a `new Function()`, copies the value's properties to it and finds no
/// rules.
static FUNCTION: LazyLock<Arc<Dto>> = LazyLock::new(|| without_rules("Function"));

/// A class that is none of the application's: it has no rules.
fn without_rules(name: &'static str) -> Arc<Dto> {
    Arc::new(Dto {
        name,
        printed: None,
        define_fields: false,
        properties: Vec::new(),
    })
}

/// `new ValidationPipe(options)`. `None` is an option that was not given.
#[derive(Clone, Copy, Debug, Default)]
pub struct Options {
    pub transform: bool,
    pub disable_error_messages: bool,
    pub whitelist: Option<bool>,
    pub forbid_non_whitelisted: Option<bool>,
    pub forbid_unknown_values: Option<bool>,
    pub skip_missing_properties: Option<bool>,
    pub stop_at_first_error: Option<bool>,
    /// `validateCustomDecorators`: validate the values of custom parameter decorators.
    pub validate_custom_decorators: bool,
}

impl Options {
    /// `Object.keys(this.validatorOptions).length > 1`: `validatorOptions` is
    /// `{ forbidUnknownValues: false, ...rest }`, so any other validator option, even
    /// `false`, makes the pipe return a plain copy of the validated object.
    fn transform_to_plain(&self) -> bool {
        self.whitelist.is_some()
            || self.forbid_non_whitelisted.is_some()
            || self.skip_missing_properties.is_some()
            || self.stop_at_first_error.is_some()
    }
}

/// `exceptionFactory(errors)`; an error is the exception it makes.
pub type ExceptionFactory = Arc<dyn Fn(Value) -> Outcome + Send + Sync>;

/// What a [`Failure`] is about.
enum Of {
    /// A property, with its value.
    Property(String, Value),
    /// One the class does not have (`forbidNonWhitelisted`).
    Unlisted(String, Value),
    /// The whole value: class-validator's `unknownValue`.
    Value,
    /// The whole parameter: the pipe's own check, with `metadata.data` or `metadata.type`.
    Parameter(&'static str),
}

/// One `ValidationError`: a property and its failed constraints, in order.
struct Failure {
    of: Of,
    constraints: Vec<(&'static str, String)>,
}

impl Failure {
    /// `error.constraints[type] = message`: a repeated type keeps its first position.
    fn set(&mut self, name: &'static str, message: String) {
        match self.constraints.iter_mut().find(|(n, _)| *n == name) {
            Some(slot) => slot.1 = message,
            None => self.constraints.push((name, message)),
        }
    }

    /// The `ValidationError` an `exceptionFactory` gets (without a `target`, as Nest asks
    /// for).
    fn to_js(&self) -> Value {
        let constraints = self.constraints.iter();
        let constraints = constraints.map(|(name, message)| (*name, Value::str(message)));
        let constraints = Value::object(constraints.collect());
        let none = || Value::array(Vec::new());
        let (value, property, children) = match &self.of {
            Of::Property(name, value) => (value.clone(), Value::str(name), none()),
            Of::Unlisted(name, value) => (value.clone(), Value::str(name), Value::Undefined),
            Of::Value => (Value::Undefined, Value::Undefined, none()),
            Of::Parameter(name) => {
                return Value::object(vec![
                    ("property", Value::str(name)),
                    ("constraints", constraints),
                    ("children", none()),
                ]);
            }
        };
        let mut error = js::Object::instance_of("ValidationError");
        error.set("value".into(), value);
        error.set("property".into(), property);
        error.set("children".into(), children);
        error.set("constraints".into(), constraints);
        Value::from_object(error)
    }
}

/// The `ValidationPipe` as a pipe of the pipeline.
pub fn validation_pipe(options: Options) -> Pipe {
    made(options, None)
}

/// The same with `exceptionFactory`.
pub fn validation_pipe_with(options: Options, factory: ExceptionFactory) -> Pipe {
    made(options, Some(factory))
}

fn made(options: Options, factory: Option<ExceptionFactory>) -> Pipe {
    Arc::new(move |value, metadata| {
        let (metadata, factory) = (metadata.clone(), factory.clone());
        Ok(js::async_fn(async move {
            transform(options, factory.as_ref(), value, &metadata).await
        }))
    })
}

/// `ValidationPipe.transform(value, metadata)`
async fn transform(
    options: Options,
    factory: Option<&ExceptionFactory>,
    value: Value,
    metadata: &ArgumentMetadata,
) -> Outcome {
    // `toValidate(metadata)`: a custom decorator's value only with
    // `validateCustomDecorators`.
    if metadata.param_type.token() == "custom" && !options.validate_custom_decorators {
        return Ok(if options.transform {
            transform_primitive(value, metadata)?
        } else {
            value
        });
    }
    let dto = match &metadata.metatype {
        Metatype::Class(dto) => Arc::clone(dto),
        Metatype::Global("Function") => Arc::clone(&FUNCTION),
        // An enum, a schema, ... in the place of the class (what swc writes). A string has
        // no rules there; an object would be copied into a `new Status()`, which throws.
        Metatype::Global(OWN_VALUE) => {
            if value.is_object() || matches!(value, Value::Null) {
                return Err(Thrown::unsupported(
                    "`ValidationPipe` with an object for a parameter whose metatype is no class"
                        .to_owned(),
                ));
            }
            js::await_value(Value::Undefined).await?;
            js::await_value(Value::Undefined).await?;
            return Ok(value);
        }
        Metatype::Global(name)
            if !matches!(
                *name,
                "String" | "Boolean" | "Number" | "Array" | "Object" | "Buffer" | "Date"
            ) =>
        {
            let made = value.is_nullish() || value.is_object();
            let kept = options.transform || options.transform_to_plain();
            // class-transformer copies an object into a `new Map()`, which the pipe gives
            // back when it transforms, or its `new X()` throws.
            if made && (kept || !CONSTRUCTIBLE.contains(name)) {
                return Err(Thrown::unsupported(format!(
                    "`ValidationPipe` with the metatype `{name}`"
                )));
            }
            without_rules(name)
        }
        _ => {
            return Ok(if options.transform {
                transform_primitive(value, metadata)?
            } else {
                value
            });
        }
    };
    // `await pendingClassValidator`, `await pendingClassTransformer`
    js::await_value(Value::Undefined).await?;
    js::await_value(Value::Undefined).await?;
    let original = value.clone();
    let is_nil = value.is_nullish();
    let value = if is_nil {
        Value::from_object(Object::new())
    } else {
        value
    };
    let is_primitive = matches!(value, Value::Bool(_) | Value::Number(_) | Value::String(_));
    strip_proto_keys(&value);
    let original_entity = plain_to_instance(Some(&dto), &value)?;
    let is_array = matches!(value, Value::Array(_));
    let ctor_not_equal = is_primitive || is_array;
    let entity = if is_primitive {
        Value::from_object(Object::instance_of(dto.name))
    } else {
        original_entity.clone()
    };
    let failures = validate(&dto, &entity, &options)?;
    // `await this.validate(...)`: class-validator's promise settles in a `then` job.
    let settled = js::promise::Promise::pending();
    js::promise::to_promise(Value::Undefined).then({
        let settled = Arc::clone(&settled);
        move |_| settled.settle(Ok(Value::Undefined))
    });
    js::await_value(Value::Promise(settled)).await?;
    if !failures.is_empty() {
        // `throw await this.exceptionFactory(errors)`
        let exception = exception(&options, factory, failures);
        js::await_value(Value::Undefined).await?;
        return Err(exception);
    }
    // `@nestjs/common` 12.2.0 added this check together with R9's change, so the R9
    // switch tells whether the installed release has it (U1).
    if ctor_not_equal && dto.has_rules() && crate::releases::get().strip_falsy_constructor {
        // `await this.hasValidationRules(metatype)`
        js::await_value(Value::Undefined).await?;
        js::await_value(Value::Undefined).await?;
        let failure = Failure {
            of: Of::Parameter(match metadata.data {
                Some(data) if !data.is_empty() => data,
                _ => metadata.param_type.token(),
            }),
            constraints: vec![(
                "isObject",
                "Validation failed (object is expected)".to_owned(),
            )],
        };
        let exception = exception(&options, factory, vec![failure]);
        js::await_value(Value::Undefined).await?;
        return Err(exception);
    }
    if options.whitelist == Some(true)
        && matches!(&entity, Value::Array(items) if !items.borrow().is_empty())
    {
        // Every element was deleted, which leaves gaps.
        return Err(Thrown::unsupported(
            "`whitelist` validation of an array for a class without a rule".to_owned(),
        ));
    }
    let entity = if is_primitive {
        original_entity
    } else {
        entity
    };
    if options.transform {
        return Ok(entity);
    }
    if is_nil {
        return Ok(original);
    }
    Ok(if options.transform_to_plain() {
        class_to_plain(&entity)?
    } else {
        value
    })
}

/// The metatype of a parameter whose type is a value of the application's, but no class
/// (`OWN_VALUE` of the frontend's collect.mjs).
const OWN_VALUE: &str = "a value";

/// Global classes that `new X()` makes an instance of, to which any property can be copied.
const CONSTRUCTIBLE: &[&str] = &[
    "Map",
    "Set",
    "WeakMap",
    "WeakSet",
    "RegExp",
    "Error",
    "TypeError",
    "RangeError",
    "SyntaxError",
    "ReferenceError",
    "EvalError",
    "URIError",
];

/// `transformPrimitive`: with `transform: true`, a named `@Param()` or `@Query()` of
/// type `boolean`, `number` or `string` is converted.
fn transform_primitive(value: Value, metadata: &ArgumentMetadata) -> Outcome {
    if metadata.data.is_none()
        || !matches!(metadata.param_type, ParamType::Param | ParamType::Query)
    {
        return Ok(value);
    }
    Ok(match (&metadata.metatype, &value) {
        (Metatype::Global("Boolean" | "Number"), Value::Undefined) => Value::Undefined,
        (Metatype::Global("Boolean"), _) => Value::Bool(
            matches!(value, Value::Bool(true))
                || matches!(&value, Value::String(s) if s.eq_str("true")),
        ),
        (Metatype::Global("Number"), _) => js::to_number(&value)?,
        (Metatype::Global("String"), Value::Undefined) => value,
        (Metatype::Global("String"), _) => js::string(&value)?,
        _ => value,
    })
}

/// `stripProtoKeys`: deletes own `__proto__`, `prototype` and `constructor` keys from
/// every object in the value, each visited once and none by recursion (a value can
/// contain itself). Before `@nestjs/common` 12.2.0 it deletes `constructor` only when
/// `value.constructor` is truthy, so an own `constructor` with a falsy value (`0`, `""`,
/// `false`, `null`) stays ([`crate::releases::Releases::strip_falsy_constructor`]).
pub(crate) fn strip_proto_keys(value: &Value) {
    let mut visited = HashSet::new();
    let mut stack = vec![value.clone()];
    while let Some(value) = stack.pop() {
        if value
            .address()
            .is_none_or(|address| !visited.insert(address))
        {
            continue;
        }
        match &value {
            Value::Array(items) => stack.extend(items.borrow().iter().cloned()),
            Value::Object(object) => {
                let mut object = object.borrow();
                for key in ["__proto__", "prototype"] {
                    object.remove(&JsString::from(key));
                }
                let constructor = JsString::from("constructor");
                // Without an own `constructor`, `value.constructor` is the prototype's
                // (truthy) and the `delete` removes nothing either way.
                let kept = !crate::releases::get().strip_falsy_constructor
                    && object
                        .get(&constructor)
                        .is_some_and(|value| !value.truthy());
                if !kept {
                    object.remove(&constructor);
                }
                stack.extend(object.entries().map(|(_, item)| item.clone()));
            }
            _ => {}
        }
    }
}

/// The levels [`plain_to_instance`] follows. class-transformer recurses until V8's stack
/// overflows, which it does well before this (Node 22, 24 and 26 answered a 500 from
/// 2,750 to 3,750 levels on, by the shape and by what ran before).
const MAX_DEPTH: usize = 10_000;

/// class-transformer's `plainToInstance(Dto, value)`: `new Dto()` (which defines the
/// class's fields, as `undefined`, when it defines fields) with the value's own
/// properties assigned (nested objects and arrays copied: no `dto` there); an array or a
/// `Set` becomes an array of instances; a primitive stays as it is. Keys `__proto__` and
/// `constructor` are never copied (left only by `stripProtoKeys` before `@nestjs/common`
/// 12.2.0).
///
/// Meeting a value again inside itself is a cycle, which class-transformer follows until
/// the stack overflows. No value is locked while its children are copied (a child can be
/// the value itself), and nothing recurses.
fn plain_to_instance(dto: Option<&Dto>, value: &Value) -> Outcome {
    // Without a class it is `classToPlain()`.
    let to_class = dto.is_some();
    let Some(first) = Copying::of(dto, value) else {
        return Ok(value.clone());
    };
    let root = first.copy.clone();
    let mut ancestors = HashSet::from([first.address]);
    let mut open = vec![first];
    while let Some(parent) = open.last_mut() {
        let Some((key, item)) = parent.rest.next() else {
            ancestors.remove(&parent.address);
            open.pop();
            continue;
        };
        if to_class && !matches!(parent.copy, Value::Array(_)) && inherited(&key, parent.function) {
            continue;
        }
        let child = Copying::of(parent.dto, &item);
        let copy = child.as_ref().map_or(item, |child| child.copy.clone());
        match &parent.copy {
            Value::Array(items) => items.borrow().push(copy),
            Value::Object(object) => object.borrow().set(key, copy),
            _ => unreachable!("a copy is an array or an object"),
        }
        if let Some(child) = child {
            if open.len() == MAX_DEPTH || !ancestors.insert(child.address) {
                return Err(crate::stack::overflow());
            }
            open.push(child);
        }
    }
    Ok(root)
}

/// An array or object [`plain_to_instance`] is copying.
struct Copying<'a> {
    address: usize,
    copy: Value,
    /// What is left to copy, cloned out of the value's lock (an item has no key).
    rest: std::vec::IntoIter<(JsString, Value)>,
    /// The class of its items (of an array of instances).
    dto: Option<&'a Dto>,
    /// Whether the copy is a `new Function()`.
    function: bool,
}

impl<'a> Copying<'a> {
    /// `None` for a value that is not copied.
    fn of(dto: Option<&'a Dto>, value: &Value) -> Option<Self> {
        let address = value.address()?;
        let items = |items: Vec<Value>| -> Vec<(JsString, Value)> {
            items.into_iter().map(|v| (JsString::new(), v)).collect()
        };
        let (rest, list) = match value {
            Value::Array(array) => (items(array.borrow().clone()), true),
            Value::Object(object) => {
                let object = object.borrow();
                match object.collection() {
                    Some(set) if object.is_set() => {
                        (items(set.entries().map(|(v, _)| v.clone()).collect()), true)
                    }
                    // `value[key]()` and its like are for properties: a function stays.
                    _ if object.function().is_some() => return None,
                    _ => {
                        let properties = object.entries().filter(|(key, _)| !skipped(key));
                        let properties = properties.map(|(key, v)| (key.clone(), v.clone()));
                        (properties.collect(), false)
                    }
                }
            }
            _ => return None,
        };
        let copy = if list {
            Value::array(Vec::new())
        } else {
            let mut out = dto.map_or_else(Object::new, Dto::instance);
            if let Some(dto) = dto.filter(|dto| dto.define_fields) {
                for (name, _) in &dto.properties {
                    out.set(JsString::from(*name), Value::Undefined);
                }
            }
            Value::from_object(out)
        };
        Some(Copying {
            address,
            copy,
            rest: rest.into_iter(),
            dto: dto.filter(|_| list),
            function: !list && dto.is_some_and(Dto::is_function),
        })
    }
}

/// class-transformer's key loop: `if (key === '__proto__' || key === 'constructor')
/// continue;`
fn skipped(key: &JsString) -> bool {
    key.eq_str("__proto__") || key.eq_str("constructor")
}

/// The keys `plainToInstance()` leaves out because the copy has a method, or a property
/// without a setter, of that name already (a function ignores `arguments` and `caller`).
fn inherited(key: &JsString, function: bool) -> bool {
    const OBJECT: &[&str] = &[
        "hasOwnProperty",
        "isPrototypeOf",
        "propertyIsEnumerable",
        "toLocaleString",
        "toString",
        "valueOf",
        "__defineGetter__",
        "__defineSetter__",
        "__lookupGetter__",
        "__lookupSetter__",
    ];
    const FUNCTION: &[&str] = &[
        "apply",
        "arguments",
        "bind",
        "call",
        "caller",
        "length",
        "name",
    ];
    let among = |names: &[&str]| names.iter().any(|name| key.eq_str(name));
    among(OBJECT) || function && among(FUNCTION)
}

/// `classToPlain(entity)`
fn class_to_plain(entity: &Value) -> Outcome {
    plain_to_instance(None, entity)
}

/// class-validator's `ValidationExecutor.execute` for a DTO instance (or an array or a
/// stand-in object), then `stripEmptyErrors`.
fn validate(dto: &Dto, entity: &Value, options: &Options) -> Result<Vec<Failure>, Thrown> {
    let mut failures = Vec::new();
    if options.forbid_unknown_values == Some(true) && !dto.has_rules() {
        failures.push(Failure {
            of: Of::Value,
            constraints: vec![(
                "unknownValue",
                "an unknown value was passed to the validate function".to_owned(),
            )],
        });
        return Ok(failures);
    }
    if options.whitelist == Some(true) {
        // (The `constructor` that `ValidationPipe` sets on a stand-in is no property to
        // class-validator: it finds `Object.prototype.constructor` for it.)
        let own: Vec<(JsString, Value)> = match entity {
            Value::Object(object) => {
                let object = object.borrow();
                object
                    .entries()
                    .map(|(k, v)| (k.clone(), v.clone()))
                    .collect()
            }
            Value::Array(items) => {
                let items = items.borrow();
                let own = items.iter().enumerate();
                own.map(|(i, v)| (JsString::from(i.to_string().as_str()), v.clone()))
                    .collect()
            }
            _ => Vec::new(),
        };
        let not_allowed = own.into_iter().filter(|(k, _)| !dto.validates(k));
        if options.forbid_non_whitelisted == Some(true) {
            for (property, value) in not_allowed {
                failures.push(Failure {
                    of: Of::Unlisted(property.to_string(), value),
                    constraints: vec![(
                        "whitelistValidation",
                        format!("property {property} should not exist"),
                    )],
                });
            }
        } else if let Value::Object(object) = entity {
            let not_allowed: Vec<JsString> = not_allowed.map(|(k, _)| k).collect();
            let mut object = object.borrow();
            for property in &not_allowed {
                object.remove(property);
            }
        }
    }
    for (property, rules) in &dto.properties {
        if rules.is_empty() {
            continue;
        }
        let value = js::get(entity, property)?;
        let mut failure = Failure {
            of: Of::Property((*property).to_owned(), value.clone()),
            constraints: Vec::new(),
        };
        if rules.contains(&Rule::IsOptional) && value.is_nullish() {
            continue;
        }
        if value.is_nullish() && options.skip_missing_properties == Some(true) {
            continue;
        }
        for rule in rules.iter().filter(|r| **r != Rule::IsOptional) {
            if options.stop_at_first_error == Some(true) && !failure.constraints.is_empty() {
                continue;
            }
            if !rule.validate(&value) {
                failure.set(rule.name(), message(rule, property, &value));
            }
        }
        if !failure.constraints.is_empty() {
            failures.push(failure);
        }
    }
    Ok(failures)
}

/// `ValidationUtils.replaceMessageSpecialTokens` for a default message.
fn message(rule: &Rule, property: &str, value: &Value) -> String {
    let mut text = rule.message(value).to_owned();
    for (index, constraint) in rule.constraints().iter().enumerate() {
        text = replace(&text, &format!("$constraint{}", index + 1), constraint);
    }
    replace(&text, "$property", property)
}

/// `text.replace(/pattern/g, replacement)` with a string replacement, where `$$` stands
/// for `$` (a property name may contain `$`; `$&` and the others cannot occur in one).
fn replace(text: &str, pattern: &str, replacement: &str) -> String {
    text.replace(pattern, &replacement.replace("$$", "$"))
}

/// The default `exceptionFactory`: `new BadRequestException(messages)`, or
/// `new BadRequestException()` with `disableErrorMessages`.
fn exception(
    options: &Options,
    factory: Option<&ExceptionFactory>,
    failures: Vec<Failure>,
) -> Thrown {
    if let Some(factory) = factory {
        let errors = failures.into_iter().map(|failure| failure.to_js());
        return match factory(Value::array(errors.collect())) {
            Err(thrown) => thrown,
            Ok(_) => Thrown::unsupported(
                "an `exceptionFactory` of `ValidationPipe` that returns no exception".to_owned(),
            ),
        };
    }
    if options.disable_error_messages {
        return Thrown::builtin(400, "Bad Request", &[]);
    }
    let messages: Vec<Value> = failures
        .into_iter()
        .flat_map(|failure| failure.constraints.into_iter().map(|(_, m)| Value::str(&m)))
        .collect();
    Thrown::builtin(400, "Bad Request", &[Value::array(messages)])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::js::json;

    fn cat() -> Arc<Dto> {
        Arc::new(Dto {
            name: "CreateCatDto",
            printed: None,
            define_fields: false,
            properties: vec![
                ("name", vec![Rule::IsNotEmpty, Rule::IsString]),
                ("age", vec![Rule::Max(30.0), Rule::Min(0.0), Rule::IsInt]),
                ("nick", vec![Rule::Length(2.0, Some(4.0)), Rule::IsOptional]),
            ],
        })
    }

    fn run(options: Options, body: &str) -> String {
        let _realm = crate::realm::enter();
        let value = json::parse(&JsString::from(body)).unwrap();
        let metadata = ArgumentMetadata {
            param_type: ParamType::Body,
            data: None,
            metatype: Metatype::Class(cat()),
            schema: None,
        };
        let out = (validation_pipe(options))(value, &metadata).unwrap();
        js::run_microtasks();
        let Value::Promise(out) = out else { panic!() };
        match out.result().unwrap() {
            Ok(v) => json::stringify(&v).unwrap().unwrap().to_string_lossy(),
            Err(thrown) => thrown.describe(),
        }
    }

    #[test]
    fn messages_in_property_then_registration_order() {
        assert_eq!(
            run(Options::default(), r#"{"age":31.5,"nick":"x"}"#),
            r#"400 {"message":["name should not be empty","name must be a string","age must not be greater than 30","age must be an integer number","nick must be longer than or equal to 2 characters"],"error":"Bad Request","statusCode":400}"#
        );
        assert_eq!(
            run(Options::default(), r#"{"name":"Tom","age":3,"x":1}"#),
            r#"{"name":"Tom","age":3,"x":1}"#
        );
    }

    #[test]
    fn whitelist_strips_or_forbids() {
        let whitelist = Options {
            whitelist: Some(true),
            ..Options::default()
        };
        assert_eq!(
            run(whitelist, r#"{"x":1,"name":"Tom","age":3}"#),
            r#"{"name":"Tom","age":3}"#
        );
        let forbid = Options {
            forbid_non_whitelisted: Some(true),
            ..whitelist
        };
        assert_eq!(
            run(forbid, r#"{"x":1,"name":"Tom","age":3,"y":2}"#),
            r#"400 {"message":["property x should not exist","property y should not exist"],"error":"Bad Request","statusCode":400}"#
        );
    }

    #[test]
    fn primitives_and_arrays_are_not_objects() {
        assert!(run(Options::default(), r#"[]"#).contains("name should not be empty"));
        let disabled = Options {
            disable_error_messages: true,
            ..Options::default()
        };
        assert_eq!(
            run(disabled, r#""x""#),
            r#"400 {"message":"Bad Request","statusCode":400}"#
        );
    }

    /// A DTO class imported with `import type`: TypeScript writes `Function`.
    #[test]
    fn a_type_without_rules_validates_nothing() {
        let run = |options: Options, name: &'static str| {
            let metadata = ArgumentMetadata {
                param_type: ParamType::Body,
                data: None,
                metatype: Metatype::Global(name),
                schema: None,
            };
            let value = json::parse(&JsString::from(r#"{"name":1,"constructor":2}"#)).unwrap();
            match (validation_pipe(options))(value, &metadata) {
                Ok(Value::Promise(out)) => {
                    js::run_microtasks();
                    out.result().unwrap()
                }
                came => came,
            }
        };
        for name in ["Function", "Map", "Error"] {
            let came = run(Options::default(), name).unwrap();
            let text = json::stringify(&came).unwrap().unwrap().to_string_lossy();
            assert_eq!(text, r#"{"name":1}"#);
        }
        let transform = Options {
            transform: true,
            ..Options::default()
        };
        let whitelist = Options {
            whitelist: Some(true),
            ..Options::default()
        };
        // The `new Function()` itself, which already has a `name`.
        for options in [transform, whitelist] {
            let made = run(options, "Function").unwrap();
            assert!(js::function::is_function(&made));
            let name = js::get(&made, "name").unwrap();
            assert!(matches!(name, Value::String(name) if name.eq_str("anonymous")));
            assert!(js::objects::own_entries(&made).unwrap().is_empty());
        }
        for (options, name) in [(transform, "Map"), (Options::default(), "URL")] {
            assert!(matches!(run(options, name), Err(Thrown::Unsupported(_))));
        }
    }

    /// `run` with a value the application made: what the pipe gives, JSON or the error.
    fn run_value(options: Options, value: Value) -> String {
        let metadata = ArgumentMetadata {
            param_type: ParamType::Body,
            data: None,
            metatype: Metatype::Class(cat()),
            schema: None,
        };
        let out = (validation_pipe(options))(value, &metadata).unwrap();
        js::run_microtasks();
        let Value::Promise(out) = out else { panic!() };
        match out.result().unwrap() {
            Ok(v) => json::stringify(&v).unwrap().unwrap().to_string_lossy(),
            Err(thrown) => thrown.report(),
        }
    }

    /// With no option, `transform` or `whitelist`: each copies the value.
    fn copying() -> [Options; 3] {
        [
            Options::default(),
            Options {
                transform: true,
                ..Options::default()
            },
            Options {
                whitelist: Some(true),
                ..Options::default()
            },
        ]
    }

    /// class-transformer follows a cycle until V8's stack overflows. (`finishes`: a value
    /// locked while its children are copied waits for its own lock for ever.)
    #[test]
    fn a_value_that_contains_itself_is_a_range_error() {
        let outs = crate::realm::finishes(|| {
            let object = |item: Value| Value::object(vec![("name", Value::str("x")), ("o", item)]);
            let own = object(Value::Null);
            js::set(&own, "o", own.clone()).unwrap();
            let list = Value::array(vec![]);
            let in_list = object(list.clone());
            js::push(&list, "list.push", vec![in_list.clone()]).unwrap();
            let nested = Value::array(vec![]);
            js::push(
                &nested,
                "nested.push",
                vec![Value::array(vec![nested.clone()])],
            )
            .unwrap();
            let first = object(Value::Null);
            let second = object(first.clone());
            js::set(&first, "o", second.clone()).unwrap();
            let in_set = object(Value::Null);
            let set = js::collections::construct(true, &[Value::array(vec![in_set.clone()])]);
            js::set(&in_set, "o", set.unwrap()).unwrap();
            // More levels than any stack holds.
            let ring = object(Value::Null);
            let mut last = ring.clone();
            for _ in 0..200_000 {
                last = object(last);
            }
            js::set(&ring, "o", last).unwrap();
            let values = [
                own.clone(),
                object(own),
                in_list,
                nested,
                second,
                in_set,
                ring,
            ];
            values
                .into_iter()
                .flat_map(|value| copying().map(|options| run_value(options, value.clone())))
                .collect::<Vec<_>>()
        });
        assert_eq!(outs.len(), 21);
        for out in outs {
            assert_eq!(out, "RangeError: Maximum call stack size exceeded");
        }
    }

    /// A value held twice is no cycle: each place gets a copy.
    #[test]
    fn a_value_held_twice_is_copied() {
        let outs = crate::realm::finishes(|| {
            let shared = Value::object(vec![("k", Value::array(vec![Value::Number(1.0)]))]);
            let value = Value::object(vec![
                ("name", Value::str("Tom")),
                ("age", Value::Number(3.0)),
                ("a", shared.clone()),
                ("b", Value::array(vec![shared.clone(), shared])),
            ]);
            copying().map(|options| run_value(options, value.clone()))
        });
        let whole = r#"{"name":"Tom","age":3,"a":{"k":[1]},"b":[{"k":[1]},{"k":[1]}]}"#.to_owned();
        let stripped = r#"{"name":"Tom","age":3}"#.to_owned();
        assert_eq!(outs, [whole.clone(), whole, stripped]);
    }

    /// R9: before `@nestjs/common` 12.2.0 a falsy own `constructor` survives
    /// `stripProtoKeys` (and comes back with the value), though class-transformer
    /// never copies it into the instance.
    #[test]
    fn falsy_constructor_follows_the_installed_release() {
        use crate::releases::{self, Releases};
        let old = Releases {
            strip_falsy_constructor: false,
            ..Releases::LATEST
        };
        for (body, kept) in [
            (r#"{"name":"x","age":1,"constructor":0}"#, true),
            (r#"{"name":"x","age":1,"constructor":null}"#, true),
            (r#"{"name":"x","age":1,"constructor":false}"#, true),
            (r#"{"name":"x","age":1,"constructor":""}"#, true),
            (r#"{"name":"x","age":1,"constructor":-0}"#, true),
            (r#"{"name":"x","age":1,"constructor":1}"#, false),
            (r#"{"name":"x","age":1,"constructor":"a"}"#, false),
            (r#"{"name":"x","age":1,"constructor":{}}"#, false),
            (r#"{"name":"x","age":1,"constructor":[]}"#, false),
        ] {
            let latest = run(Options::default(), body);
            assert_eq!(latest, r#"{"name":"x","age":1}"#, "{body}");
            let before = releases::with(old, || run(Options::default(), body));
            if kept {
                assert!(before.contains(r#""constructor""#), "{body}: {before}");
            } else {
                assert_eq!(before, latest, "{body}");
            }
        }
        // Nested objects the same; objects inside arrays the same.
        let nested = r#"{"name":"x","age":1,"o":{"constructor":0,"k":[{"constructor":""}]}}"#;
        assert_eq!(
            releases::with(old, || run(Options::default(), nested)),
            r#"{"name":"x","age":1,"o":{"constructor":0,"k":[{"constructor":""}]}}"#
        );
        assert_eq!(
            run(Options::default(), nested),
            r#"{"name":"x","age":1,"o":{"k":[{}]}}"#
        );
        // What comes back through class-transformer has no `constructor` either way.
        for options in [
            Options {
                transform: true,
                ..Options::default()
            },
            Options {
                whitelist: Some(true),
                ..Options::default()
            },
            Options {
                whitelist: Some(true),
                forbid_non_whitelisted: Some(true),
                ..Options::default()
            },
        ] {
            let body = r#"{"name":"x","age":1,"constructor":0}"#;
            assert_eq!(
                releases::with(old, || run(options, body)),
                run(options, body)
            );
            assert!(!run(options, body).contains("constructor"));
        }
    }

    /// U1: `@nestjs/common` 12.2.0 answers an array or a primitive given to a DTO that
    /// has rules with "object is expected", even when the stand-in passed them.
    #[test]
    fn object_expected_follows_the_installed_release() {
        use crate::releases::{self, Releases};
        let optional = Arc::new(Dto {
            name: "OptionalDto",
            printed: None,
            define_fields: false,
            properties: vec![("nick", vec![Rule::IsString, Rule::IsOptional])],
        });
        let run = |body: &str| {
            let _realm = crate::realm::enter();
            let value = json::parse(&JsString::from(body)).unwrap();
            let metadata = ArgumentMetadata {
                param_type: ParamType::Body,
                data: None,
                metatype: Metatype::Class(Arc::clone(&optional)),
                schema: None,
            };
            let out = (validation_pipe(Options::default()))(value, &metadata).unwrap();
            js::run_microtasks();
            let Value::Promise(out) = out else { panic!() };
            match out.result().unwrap() {
                Ok(v) => json::stringify(&v).unwrap().unwrap().to_string_lossy(),
                Err(thrown) => thrown.describe(),
            }
        };
        let old = Releases {
            strip_falsy_constructor: false,
            ..Releases::LATEST
        };
        for body in ["[]", "[1]", r#""x""#, "1", "true"] {
            assert_eq!(
                run(body),
                r#"400 {"message":["Validation failed (object is expected)"],"error":"Bad Request","statusCode":400}"#,
                "{body}"
            );
            assert_eq!(releases::with(old, || run(body)), body);
        }
        assert_eq!(run(r#"{"nick":"x"}"#), r#"{"nick":"x"}"#);
    }

    #[test]
    fn length_counts_like_validator_js() {
        assert!(is_length(&JsString::from("😀a"), 2.0, Some(2.0)));
        assert!(is_length(&JsString::from("a\u{FE0F}b"), 2.0, Some(2.0)));
        assert!(!is_length(&JsString::from("abc"), 0.0, Some(2.0)));
    }
}
