//! `@nestjs/platform-express`'s multer support (12.5.0 to 12.7.x) over multer 2.5.0 with
//! its memory storage: `FileInterceptor`, `FilesInterceptor`, `FileFieldsInterceptor`,
//! `AnyFilesInterceptor` and `NoFilesInterceptor`, with the options of the
//! `MulterModule` their module imports (`MULTER_MODULE_OPTIONS`) merged with their own
//! (`mergeMulterOptions`, `applyDefaultLimits`), multer's middleware
//! (`lib/make-middleware.js`: the request's type, busboy's events, the limits, the
//! files each field may have, `req.body` through append-field) and what Nest does once
//! multer is done (`runMulter`: `transformException`, `closeArrayGaps`;
//! `rejectPrototypePoisoning`).
//!
//! The body is parsed by [`busboy`] (a port of busboy 1.6.0) and built by [`fields`]
//! (append-field 1.0.0). Disk storage, storage engines, `fileFilter`, `streamHandler`
//! and `limits` given as a function are refused where they are written (the frontend)
//! or when the interceptor is created (options a `registerAsync()` factory returns).
//!
//! What differs between the releases (`Release`):
//! - 12.6.1 added `rejectPrototypePoisoning()` (a body with a `__proto__` key or a
//!   `constructor.prototype` path fails with `Invalid field name`) and gives a `NaN`
//!   `parts`, `fieldNestingDepth` or `fieldArrayIndexLimit` its default (before, multer
//!   refuses it when the interceptor is created);
//! - 12.7.0 fails a file whose name holds a NUL character with `Invalid file name`,
//!   lowered the default `fieldNestingDepth` from 32 to 5, and drops a route's `NaN`
//!   limit of those three before the merge, so that the module's stays.

pub mod busboy;
pub mod fields;
pub mod parse_file;

use std::sync::{Arc, Mutex, PoisonError};

use bytes::Bytes;

use crate::{
    Thrown, Value,
    di::{Injected, Instance},
    js::{self, JsString, Object, promise::Promise},
    payload::{Broken, Payload},
    pipeline,
    request::Request,
};

use fields::{Node, Obj};

/// A limit's value in multer's options.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Limit {
    Undefined,
    Null,
    Number(f64),
}

impl Limit {
    /// `value == null`
    fn is_nil(self) -> bool {
        matches!(self, Limit::Undefined | Limit::Null)
    }

    fn number(self) -> Option<f64> {
        match self {
            Limit::Number(n) => Some(n),
            _ => None,
        }
    }

    /// `x > limit` in JavaScript: `null` is `0`, `undefined` is `NaN`.
    fn exceeded_by(self, x: f64) -> bool {
        match self {
            Limit::Undefined => false,
            Limit::Null => x > 0.0,
            Limit::Number(n) => x > n,
        }
    }

    fn describe(self) -> String {
        match self {
            Limit::Undefined => "undefined".to_owned(),
            Limit::Null => "null".to_owned(),
            Limit::Number(n) => js::number::to_string(n),
        }
    }
}

/// Which files a route accepts: the multer middleware the interceptor runs.
#[derive(Clone, Debug, PartialEq)]
pub enum Accept {
    /// `FileInterceptor(name)`: `multer.single(name)`, the file in `req.file`.
    Single(JsString),
    /// `FilesInterceptor(name, maxCount)`: `multer.array(name, maxCount)`, `req.files`
    /// an array (`None`: no `maxCount`, any number).
    Array(JsString, Option<f64>),
    /// `FileFieldsInterceptor(fields)`: `multer.fields(fields)`, `req.files` an object
    /// of arrays by field name.
    Fields(Vec<(JsString, Option<f64>)>),
    /// `NoFilesInterceptor()`: `multer.none()`.
    None,
    /// `AnyFilesInterceptor()`: `multer.any()`, `req.files` an array.
    Any,
}

impl Accept {
    pub fn single(name: &str) -> Accept {
        Accept::Single(JsString::from(name))
    }

    pub fn array(name: &str, max_count: Option<f64>) -> Accept {
        Accept::Array(JsString::from(name), max_count)
    }

    pub fn fields(fields: &[(&str, Option<f64>)]) -> Accept {
        Accept::Fields(
            fields
                .iter()
                .map(|(name, max)| (JsString::from(*name), *max))
                .collect(),
        )
    }
}

impl Given {
    /// An interceptor's own options, as the build read them.
    pub fn new(
        limits: Option<Option<&[(&str, Limit)]>>,
        preserve_path: Option<Value>,
        def_param_charset: Option<Value>,
        def_charset: Option<Value>,
    ) -> Given {
        Given {
            limits: limits.map(|limits| {
                limits.map(|limits| {
                    limits
                        .iter()
                        .map(|(key, limit)| (JsString::from(*key), *limit))
                        .collect()
                })
            }),
            preserve_path,
            def_param_charset,
            def_charset,
        }
    }
}

/// The releases of @nestjs/platform-express that answer differently (see the module's
/// documentation).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Release {
    /// 12.6.1 or later.
    pub from_12_6_1: bool,
    /// 12.7.0 or later.
    pub from_12_7_0: bool,
}

impl Release {
    pub const CURRENT: Release = Release {
        from_12_6_1: true,
        from_12_7_0: true,
    };
}

/// Options of multer as a JavaScript object holds them: the ones the runtime reads.
#[derive(Clone, Debug, Default)]
pub struct Given {
    /// `limits`: `None` when the key is absent; its own keys in order otherwise
    /// (`Some(None)`: `null` or `undefined`).
    pub limits: Option<Option<Vec<(JsString, Limit)>>>,
    pub preserve_path: Option<Value>,
    pub def_param_charset: Option<Value>,
    pub def_charset: Option<Value>,
}

/// What the interceptor creates multer with (`applyDefaultLimits(mergeMulterOptions(
/// options, localOptions))`), as multer and busboy read it.
#[derive(Clone, Debug, PartialEq)]
pub struct Options {
    /// The merged `limits` with the defaults Nest adds, own keys in order.
    pub limits: Vec<(JsString, Limit)>,
    pub preserve_path: bool,
    /// `options.defParamCharset || 'latin1'` (`None` for a truthy value that is no
    /// string: busboy then decodes no parameter).
    pub def_param_charset: Option<JsString>,
    /// `options.defCharset` when it is a non-empty string.
    pub def_charset: Option<JsString>,
}

/// Reads one of multer's options objects (`MULTER_MODULE_OPTIONS`, a value of the
/// application) as far as the runtime supports it; `Err` says what it does not.
pub fn read_given(options: &Value, what: &str) -> Result<Given, String> {
    let object = match options {
        Value::Undefined => return Ok(Given::default()),
        Value::Object(object) => object.borrow(),
        _ => return Err(format!("{what} that is not an object")),
    };
    if !object.is_plain() || object.function().is_some() {
        return Err(format!("{what} that is not a plain object"));
    }
    let mut given = Given::default();
    for (key, value) in object.entries() {
        let name = key.to_string_lossy();
        match name.as_str() {
            "limits" => {
                given.limits = Some(match value {
                    Value::Undefined | Value::Null => None,
                    Value::Object(limits) => {
                        let limits = limits.borrow();
                        if !limits.is_plain() || limits.function().is_some() {
                            return Err(format!(
                                "{what} whose `limits` is not a plain object (a function of the request is not supported yet)"
                            ));
                        }
                        let mut entries = Vec::new();
                        for (key, value) in limits.entries() {
                            let limit = match value {
                                Value::Undefined => Limit::Undefined,
                                Value::Null => Limit::Null,
                                Value::Number(n) => Limit::Number(*n),
                                _ => {
                                    return Err(format!(
                                        "{what} whose `limits.{}` is no number: multer refuses it with a `TypeError` when the interceptor is created",
                                        key.to_string_lossy()
                                    ));
                                }
                            };
                            entries.push((key.clone(), limit));
                        }
                        Some(entries)
                    }
                    _ => {
                        return Err(format!("{what} whose `limits` is not a plain object"));
                    }
                });
            }
            "preservePath" => given.preserve_path = Some(value.clone()),
            "defParamCharset" => given.def_param_charset = Some(value.clone()),
            "defCharset" => given.def_charset = Some(value.clone()),
            // Only the buffering of the streams: nothing a request can see.
            "highWaterMark" | "fileHwm" => {}
            "dest" | "storage" if value.truthy() => {
                return Err(format!(
                    "{what} with `{name}`: files are kept in memory only (disk storage and storage engines are not supported)"
                ));
            }
            "fileFilter" if value.truthy() => {
                return Err(format!(
                    "{what} with a `fileFilter`, which is not supported yet"
                ));
            }
            "streamHandler" if !matches!(value, Value::Undefined) => {
                return Err(format!(
                    "{what} with a `streamHandler`, which is not supported"
                ));
            }
            "dest" | "storage" | "fileFilter" | "streamHandler" => {}
            other => {
                return Err(format!(
                    "{what} with `{other}`, which is not an option of multer that nest-ultrafast reads"
                ));
            }
        }
    }
    Ok(given)
}

/// `mergeMulterOptions(options, localOptions)`, then `applyDefaultLimits()`, then what
/// `new Multer()` checks (`validateLimits`): the options of one interceptor.
pub fn merge(module: &Given, local: &Given, release: Release) -> Result<Options, String> {
    // `{ ...options, ...withoutNil(localOptions) }`
    let pick = |local: &Option<Value>, module: &Option<Value>| -> Option<Value> {
        match local {
            Some(value) if !value.is_nullish() => Some(value.clone()),
            _ => module.clone(),
        }
    };
    let local_limits = local.limits.clone().flatten();
    let module_limits = module.limits.clone();
    let mut limits: Option<Vec<(JsString, Limit)>> = match (&module_limits, &local_limits) {
        // Both plain objects: merged key by key.
        (Some(Some(module)), Some(local)) => {
            let mut merged = module.clone();
            for (key, limit) in local {
                let defaulted_when_nan = ["parts", "fieldNestingDepth", "fieldArrayIndexLimit"]
                    .iter()
                    .any(|k| *key == JsString::from(*k));
                let unset = limit.is_nil()
                    || (release.from_12_7_0
                        && defaulted_when_nan
                        && limit.number().is_some_and(f64::is_nan));
                if unset {
                    continue;
                }
                set_limit(&mut merged, key.clone(), *limit);
            }
            Some(merged)
        }
        (_, Some(local)) => Some(local.clone()),
        (Some(module), None) => module.clone(),
        (None, None) => None,
    };
    // `applyDefaultLimits`: `{ ...limits, fieldNestingDepth, fieldArrayIndexLimit, parts }`
    let mut defaulted = limits.take().unwrap_or_default();
    let nesting = if release.from_12_7_0 { 5.0 } else { 32.0 };
    for (key, default) in [
        ("fieldNestingDepth", nesting),
        ("fieldArrayIndexLimit", 1000.0),
        ("parts", 1000.0),
    ] {
        let key = JsString::from(key);
        let given = defaulted
            .iter()
            .find(|(k, _)| *k == key)
            .map(|(_, v)| *v)
            .unwrap_or(Limit::Undefined);
        let resolved =
            if given.is_nil() || (release.from_12_6_1 && given.number().is_some_and(f64::is_nan)) {
                Limit::Number(default)
            } else {
                given
            };
        set_limit(&mut defaulted, key, resolved);
    }
    // `validateLimits(limits)` in `new Multer()`.
    for (key, limit) in &defaulted {
        let ok = match limit {
            Limit::Undefined | Limit::Null => true,
            Limit::Number(n) => (n.fract() == 0.0 && *n >= 0.0) || *n == f64::INFINITY,
        };
        if !ok {
            return Err(format!(
                "`limits.{}` of a multer interceptor is {}: multer refuses it with a `TypeError` (\"Expected limits.{} to be a non-negative integer or Infinity\") when the interceptor is created, which is not reproduced",
                key.to_string_lossy(),
                limit.describe(),
                key.to_string_lossy()
            ));
        }
    }
    let preserve_path =
        pick(&local.preserve_path, &module.preserve_path).is_some_and(|v| v.truthy());
    // `options.defParamCharset || 'latin1'`
    let def_param_charset = match pick(&local.def_param_charset, &module.def_param_charset) {
        Some(value) if value.truthy() => match value {
            Value::String(s) => Some(s),
            _ => None,
        },
        _ => Some(JsString::from("latin1")),
    };
    let def_charset = match pick(&local.def_charset, &module.def_charset) {
        Some(Value::String(s)) if !s.is_empty() => Some(s),
        Some(value) if value.truthy() => {
            return Err(
                "a `defCharset` of multer that is not a string, which busboy fails on while it parses"
                    .to_owned(),
            );
        }
        _ => None,
    };
    Ok(Options {
        limits: defaulted,
        preserve_path,
        def_param_charset,
        def_charset,
    })
}

fn set_limit(limits: &mut Vec<(JsString, Limit)>, key: JsString, limit: Limit) {
    match limits.iter_mut().find(|(k, _)| *k == key) {
        Some(slot) => slot.1 = limit,
        None => limits.push((key, limit)),
    }
}

impl Options {
    fn limit(&self, key: &str) -> Option<Limit> {
        let key = JsString::from(key);
        self.limits.iter().find(|(k, _)| *k == key).map(|(_, v)| *v)
    }

    /// What multer passes to busboy (`busboyLimits`), as busboy reads it.
    fn busboy(&self) -> busboy::Config {
        let mut limits = busboy::Limits::default();
        let number = |key: &str| self.limit(key).and_then(Limit::number);
        // multer passes one more than its limits, so that busboy reports a limit only
        // once it is exceeded; `fieldSize` defaults to busboy's 1 MiB.
        let field_size = number("fieldSize").unwrap_or(1024.0 * 1024.0);
        limits.field_size = if field_size.is_finite() {
            field_size + 1.0
        } else {
            field_size
        };
        let plus_one = |n: Option<f64>, default: f64| match n {
            Some(n) if n.is_finite() => n + 1.0,
            Some(n) => n,
            None => default,
        };
        limits.file_size = plus_one(number("fileSize"), f64::INFINITY);
        limits.parts = plus_one(number("parts"), f64::INFINITY);
        limits.files = number("files").unwrap_or(f64::INFINITY);
        limits.fields = number("fields").unwrap_or(f64::INFINITY);
        busboy::Config {
            limits,
            def_param_charset: self.def_param_charset.clone(),
            def_charset: self.def_charset.clone(),
            preserve_path: self.preserve_path,
        }
    }
}

/// An error multer fails the request with.
#[derive(Clone, Debug, PartialEq)]
enum Failure {
    /// A `MulterError`: its code and field (`field` only when truthy).
    Multer(&'static str, Option<JsString>),
    /// busboy's `Error` with this message.
    Busboy(JsString),
    /// An HttpException (12.7's `Invalid file name`).
    Http(&'static str),
}

/// `MulterError`'s messages (and the same in Nest's `multerExceptions`).
fn multer_message(code: &str) -> &'static str {
    match code {
        "LIMIT_PART_COUNT" => "Too many parts",
        "LIMIT_FILE_SIZE" => "File too large",
        "LIMIT_FILE_COUNT" => "Too many files",
        "LIMIT_FIELD_KEY" => "Field name too long",
        "LIMIT_FIELD_VALUE" => "Field value too long",
        "LIMIT_FIELD_COUNT" => "Too many fields",
        "LIMIT_UNEXPECTED_FILE" => "Unexpected file field",
        "MISSING_FIELD_NAME" => "Field name missing",
        "LIMIT_FIELD_NESTING" => "Field name nesting too deep",
        "LIMIT_FIELD_ARRAY_INDEX" => "Field name array index too large",
        _ => "Invalid field name",
    }
}

/// `new BadRequestException(message, { cause })` and the like. The `cause` (multer's
/// error) is no part of the response.
fn exception(status: u16, description: &str, message: JsString) -> Thrown {
    Thrown::builtin(
        status,
        description,
        &[Value::String(message), Value::from_object(Object::new())],
    )
}

/// `transformException(error)` of `multer.utils.js`.
fn transform(failure: Failure) -> Thrown {
    match failure {
        Failure::Multer("LIMIT_FILE_SIZE", _) => exception(
            413,
            "Payload Too Large",
            JsString::from(multer_message("LIMIT_FILE_SIZE")),
        ),
        Failure::Multer(code, field) => {
            let mut message = JsString::from(multer_message(code)).units().to_vec();
            if let Some(field) = field {
                message.extend(" - ".encode_utf16());
                message.extend_from_slice(field.units());
            }
            exception(400, "Bad Request", JsString::from_units(message))
        }
        Failure::Http(message) => exception(400, "Bad Request", JsString::from(message)),
        Failure::Busboy(message) => {
            let text = message.to_string_lossy();
            match text.as_str() {
                "Multipart: Boundary not found" => exception(400, "Bad Request", message),
                "Malformed part header" | "Unexpected end of form" | "Unexpected end of file" => {
                    exception(
                        400,
                        "Bad Request",
                        JsString::from(format!("Multipart: {text}").as_str()),
                    )
                }
                _ if text.starts_with("Unsupported content type") => exception(
                    415,
                    "Unsupported Media Type",
                    JsString::from("Unsupported content type"),
                ),
                // `Malformed content type`: not mapped, a 500.
                _ => Thrown::exact_error(format!("Error: {text}")),
            }
        }
    }
}

/// What multer did with a request.
#[derive(Debug)]
pub enum Outcome {
    /// Not a multipart request with a body: multer calls `next()` and changes nothing.
    Skipped,
    /// `req.body`, and `req.file` / `req.files` as the strategy sets them.
    Parsed {
        body: Value,
        file: Option<Value>,
        files: Option<Value>,
    },
    Failed(Thrown),
}

/// `typeis(req, ['multipart'])` of type-is 1.6.18 (media-typer 0.3.0): the request has
/// a body and its type is `multipart/*`.
pub fn is_multipart(content_type: Option<&JsString>, has_body: bool) -> bool {
    has_body
        && content_type.is_some_and(|value| media_type(value).is_some_and(|t| t == "multipart"))
}

/// media-typer 0.3.0's `parse()` then `format()` without parameters: the type of a
/// valid media type, or `None` where type-is's `tryNormalizeType` gives `null`.
fn media_type(value: &JsString) -> Option<String> {
    if value.is_empty() {
        return None;
    }
    let text: Vec<u16> = value.units().to_vec();
    let semicolon = text.iter().position(|&u| u == u16::from(b';'));
    let head = &text[..semicolon.unwrap_or(text.len())];
    // `typeRegExp` on the lower-cased type: `^ *(type)\/(subtype) *$`
    let lower: Vec<u16> = head
        .iter()
        .map(|&u| {
            if (u16::from(b'A')..=u16::from(b'Z')).contains(&u) {
                u + 32
            } else {
                u
            }
        })
        .collect();
    let head = String::from_utf16(&lower).ok()?;
    let trimmed = head.trim_start_matches(' ').trim_end_matches(' ');
    let (kind, subtype) = trimmed.split_once('/')?;
    let alnum = |c: char| c.is_ascii_alphanumeric();
    let type_name = |s: &str, extra: &str| {
        let mut chars = s.chars();
        chars.next().is_some_and(alnum)
            && s.len() <= 127
            && chars.all(|c| alnum(c) || extra.contains(c))
    };
    if !type_name(kind, "!#$&^_-") || !type_name(subtype, "!#$&^_.+-") {
        return None;
    }
    // `format()`: the subtype before the last `+` and the suffix after it.
    let (base, suffix) = match subtype.rfind('+') {
        Some(at) => (&subtype[..at], Some(&subtype[at + 1..])),
        None => (subtype, None),
    };
    if !type_name(base, "!#$&^_.-") {
        return None;
    }
    if let Some(suffix) = suffix
        && !suffix.is_empty()
        && !type_name(suffix, "!#$&^_-")
    {
        return None;
    }
    // The parameters: `paramRegExp` must match from the first `;` to the end.
    if let Some(at) = semicolon
        && !params_match(&text[at..])
    {
        return None;
    }
    Some(kind.to_owned())
}

/// `/; *([token]+) *= *("(?:[ !\x23-\x5b\x5d-\x7e\x80-\xff]|\\[\x20-\x7e])*"|[token]+) */g`
/// matched over and over from the start of `text` to its end.
fn params_match(text: &[u16]) -> bool {
    let token = |u: u16| {
        u < 128 && {
            let c = u as u8 as char;
            c.is_ascii_alphanumeric() || "!#$%&'*+-.^_`|~".contains(c)
        }
    };
    let spaces = |at: &mut usize| {
        while text.get(*at) == Some(&u16::from(b' ')) {
            *at += 1;
        }
    };
    let mut at = 0;
    while at < text.len() {
        if text[at] != u16::from(b';') {
            return false;
        }
        at += 1;
        spaces(&mut at);
        let start = at;
        while text.get(at).is_some_and(|&u| token(u)) {
            at += 1;
        }
        if at == start {
            return false;
        }
        spaces(&mut at);
        if text.get(at) != Some(&u16::from(b'=')) {
            return false;
        }
        at += 1;
        spaces(&mut at);
        if text.get(at) == Some(&u16::from(b'"')) {
            at += 1;
            loop {
                match text.get(at) {
                    Some(&u) if u == u16::from(b'"') => {
                        at += 1;
                        break;
                    }
                    Some(&u) if u == u16::from(b'\\') => match text.get(at + 1) {
                        Some(&next) if (0x20..=0x7e).contains(&next) => at += 2,
                        _ => return false,
                    },
                    Some(&u)
                        if u == 0x20
                            || u == 0x21
                            || (0x23..=0x5b).contains(&u)
                            || (0x5d..=0x7e).contains(&u)
                            || (0x80..=0xff).contains(&u) =>
                    {
                        at += 1
                    }
                    _ => return false,
                }
            }
        } else {
            let start = at;
            while text.get(at).is_some_and(|&u| token(u)) {
                at += 1;
            }
            if at == start {
                return false;
            }
        }
        spaces(&mut at);
    }
    true
}

/// One file as multer handles it.
struct File {
    fieldname: JsString,
    originalname: JsString,
    encoding: JsString,
    mimetype: JsString,
    accepted: bool,
    ended: bool,
}

/// multer's middleware over a request with `content_type` (the header as Node gives
/// it), `has_body` (`transfer-encoding` or `content-length` is there) and the body
/// bytes, then `runMulter()`'s and `rejectPrototypePoisoning()`'s steps.
pub fn run(
    content_type: Option<&JsString>,
    has_body: bool,
    payload: &[u8],
    options: &Options,
    accept: &Accept,
    release: Release,
) -> Outcome {
    if !is_multipart(content_type, has_body) {
        return Outcome::Skipped;
    }
    let content_type = content_type.expect("a multipart request has a type");
    match busboy::parse(content_type, payload, &options.busboy()) {
        Ok(parsed) => handle(&parsed.events, Some(&parsed), options, accept, release)
            .expect("a whole body has an outcome"),
        Err(refused) => Outcome::Failed(transform(Failure::Busboy(refused.message(content_type)))),
    }
}

/// Whether what comes after `start`, the first bytes of a multipart body, changes nothing
/// any more: multer fails a request with its first error and drops the rest of the body.
pub fn decided(
    content_type: &JsString,
    start: &[u8],
    options: &Options,
    accept: &Accept,
    release: Release,
) -> bool {
    match busboy::parse_start(content_type, start, &options.busboy()) {
        Ok(events) => handle(&events, None, options, accept, release).is_some(),
        Err(_) => true,
    }
}

/// What multer does with busboy's `events`, then with the end of the body (`parsed`).
/// Without the end, only an error is an outcome.
fn handle(
    events: &[busboy::Event],
    parsed: Option<&busboy::Parsed>,
    options: &Options,
    accept: &Accept,
    release: Release,
) -> Option<Outcome> {
    let field_name_size = options.limit("fieldNameSize");
    let nesting = options.limit("fieldNestingDepth");
    let index_limit = options.limit("fieldArrayIndexLimit");
    // `filesLeft` of the strategy's fields (`any()` has no such filter).
    let mut files_left: Option<Vec<(JsString, f64)>> = match accept {
        Accept::Single(name) => Some(vec![(name.clone(), 1.0)]),
        Accept::Array(name, max) => Some(vec![(name.clone(), max.unwrap_or(f64::INFINITY))]),
        Accept::Fields(fields) => {
            let mut left: Vec<(JsString, f64)> = Vec::new();
            for (name, max) in fields {
                let max = max.unwrap_or(f64::INFINITY);
                match left.iter_mut().find(|(n, _)| n == name) {
                    Some(slot) => slot.1 = max,
                    None => left.push((name.clone(), max)),
                }
            }
            Some(left)
        }
        Accept::None => Some(Vec::new()),
        Accept::Any => None,
    };
    let mut failure: Option<Failure> = None;
    fn fail(failure_now: Failure, failure: &mut Option<Failure>) {
        if failure.is_none() {
            *failure = Some(failure_now);
        }
    }
    let mut body = Node::Object(Obj::new());
    let mut files: Vec<Option<File>> = Vec::new();
    let mut refused: Option<String> = None;
    let length = |name: &JsString| name.units().len() as f64;
    for event in events {
        match event {
            busboy::Event::Field {
                name,
                value,
                value_truncated,
                ..
            } => {
                let Some(raw) = name else {
                    fail(Failure::Multer("MISSING_FIELD_NAME", None), &mut failure);
                    continue;
                };
                let name = fields::decode_form_data_name(raw);
                let named = (!name.is_empty()).then(|| name.clone());
                if *value_truncated {
                    fail(Failure::Multer("LIMIT_FIELD_VALUE", named), &mut failure);
                    continue;
                }
                if field_name_size.is_some_and(|limit| limit.exceeded_by(length(raw))) {
                    fail(Failure::Multer("LIMIT_FIELD_KEY", None), &mut failure);
                    continue;
                }
                if nesting.is_some_and(|limit| limit.exceeded_by(fields::nesting(&name) as f64)) {
                    fail(Failure::Multer("LIMIT_FIELD_NESTING", named), &mut failure);
                    continue;
                }
                if let Some(limit) = index_limit
                    && fields::exceeds_array_index_limit(&name, |n| limit.exceeded_by(n))
                {
                    fail(
                        Failure::Multer("LIMIT_FIELD_ARRAY_INDEX", named),
                        &mut failure,
                    );
                    continue;
                }
                let value = value.clone().map_or(Node::Undefined, Node::Str);
                match fields::append_field(&mut body, &name, value) {
                    Ok(()) => {}
                    Err(fields::Failed::Threw) => {
                        fail(Failure::Multer("INVALID_FIELD_NAME", named), &mut failure);
                    }
                    Err(fields::Failed::NotAnIndex) => {
                        if failure.is_none() && refused.is_none() {
                            refused = Some(format!(
                                "a multipart field name with an array index past 4294967294 (`{}`), which makes a property of the array",
                                name.to_string_lossy()
                            ));
                        }
                    }
                }
            }
            busboy::Event::File {
                index,
                name,
                filename,
                encoding,
                mime_type,
            } => {
                while files.len() <= *index {
                    files.push(None);
                }
                let Some(raw) = name else {
                    fail(Failure::Multer("MISSING_FIELD_NAME", None), &mut failure);
                    continue;
                };
                let fieldname = fields::decode_form_data_name(raw);
                // `if (!filename) return fileStream.resume()`
                let Some(filename) = filename.as_ref().filter(|f| !f.is_empty()) else {
                    continue;
                };
                if field_name_size.is_some_and(|limit| limit.exceeded_by(length(raw))) {
                    fail(Failure::Multer("LIMIT_FIELD_KEY", None), &mut failure);
                    continue;
                }
                let originalname = fields::decode_form_data_name(filename);
                let named = (!fieldname.is_empty()).then(|| fieldname.clone());
                // The file filter: `filesLeft`, then (12.7) Nest's NUL check.
                if let Some(left) = &mut files_left {
                    let slot = left.iter_mut().find(|(n, _)| *n == fieldname);
                    let count = slot.as_ref().map_or(0.0, |(_, c)| *c);
                    // `(filesLeft[name] || 0) <= 0`
                    if count.is_nan() || count <= 0.0 {
                        fail(
                            Failure::Multer("LIMIT_UNEXPECTED_FILE", named),
                            &mut failure,
                        );
                        continue;
                    }
                    if let Some((_, count)) = slot {
                        *count -= 1.0;
                    }
                }
                if release.from_12_7_0 && originalname.units().contains(&0) {
                    if let Some(left) = &mut files_left
                        && let Some((_, count)) = left.iter_mut().find(|(n, _)| *n == fieldname)
                    {
                        *count += 1.0;
                    }
                    fail(Failure::Http("Invalid file name"), &mut failure);
                    continue;
                }
                // Accepted, unless the request failed already.
                files[*index] = Some(File {
                    fieldname,
                    originalname,
                    encoding: encoding.clone(),
                    mimetype: mime_type.clone(),
                    accepted: failure.is_none(),
                    ended: false,
                });
            }
            busboy::Event::FileLimit { index } => {
                if let Some(Some(file)) = files.get(*index)
                    && file.accepted
                {
                    let named = (!file.fieldname.is_empty()).then(|| file.fieldname.clone());
                    fail(Failure::Multer("LIMIT_FILE_SIZE", named), &mut failure);
                }
            }
            busboy::Event::FileEnd { index } => {
                if let Some(Some(file)) = files.get_mut(*index) {
                    file.ended = true;
                }
            }
            busboy::Event::FilesLimit => {
                fail(Failure::Multer("LIMIT_FILE_COUNT", None), &mut failure)
            }
            busboy::Event::FieldsLimit => {
                fail(Failure::Multer("LIMIT_FIELD_COUNT", None), &mut failure)
            }
            busboy::Event::PartsLimit => {
                fail(Failure::Multer("LIMIT_PART_COUNT", None), &mut failure)
            }
            busboy::Event::Error(message) => {
                fail(Failure::Busboy(JsString::from(*message)), &mut failure)
            }
        }
    }
    let Some(parsed) = parsed else {
        return failure.map(|failure| Outcome::Failed(transform(failure)));
    };
    let open = files
        .iter()
        .flatten()
        .any(|file| file.accepted && !file.ended);
    match &parsed.finish {
        busboy::Finish::Closed => {}
        busboy::Finish::Failed(message) => {
            fail(Failure::Busboy(JsString::from(*message)), &mut failure)
        }
        busboy::Finish::Hangs => {}
    }
    if parsed.finish == busboy::Finish::Hangs && (open || failure.is_none()) {
        return Some(Outcome::Failed(Thrown::unsupported(
            "a multipart body with a file part after the closing boundary that never ends: Node's busboy waits for it, and the request never gets a response".to_owned(),
        )));
    }
    if let Some(failure) = failure {
        return Some(Outcome::Failed(transform(failure)));
    }
    if let Some(refused) = refused {
        return Some(Outcome::Failed(Thrown::unsupported(refused)));
    }
    // `rejectPrototypePoisoning()`
    if release.from_12_6_1 && fields::has_prototype_key(&body) {
        return Some(Outcome::Failed(exception(
            400,
            "Bad Request",
            JsString::from("Invalid field name"),
        )));
    }
    let file_value = |index: usize, file: &File| -> Value {
        let data = parsed.files[index].clone();
        let size = data.len() as f64;
        let mut object = Object::new();
        object.set(
            JsString::from("fieldname"),
            Value::String(file.fieldname.clone()),
        );
        object.set(
            JsString::from("originalname"),
            Value::String(file.originalname.clone()),
        );
        object.set(
            JsString::from("encoding"),
            Value::String(file.encoding.clone()),
        );
        object.set(
            JsString::from("mimetype"),
            Value::String(file.mimetype.clone()),
        );
        object.set(JsString::from("buffer"), js::node::buffer(data));
        object.set(JsString::from("size"), Value::Number(size));
        Value::from_object(object)
    };
    let accepted: Vec<(usize, &File)> = files
        .iter()
        .enumerate()
        .filter_map(|(i, f)| f.as_ref().filter(|f| f.accepted).map(|f| (i, f)))
        .collect();
    let (file, files) = match accept {
        Accept::Single(_) => (accepted.last().map(|(i, f)| file_value(*i, f)), None),
        Accept::Array(..) | Accept::Any => (
            None,
            Some(Value::array(
                accepted.iter().map(|(i, f)| file_value(*i, f)).collect(),
            )),
        ),
        Accept::Fields(_) => {
            let mut groups: Vec<(JsString, Vec<Value>)> = Vec::new();
            for (i, f) in &accepted {
                let value = file_value(*i, f);
                match groups.iter_mut().find(|(n, _)| *n == f.fieldname) {
                    Some((_, list)) => list.push(value),
                    None => groups.push((f.fieldname.clone(), vec![value])),
                }
            }
            let mut object = Object::with_null_prototype();
            for (name, list) in groups {
                object.set(name, Value::array(list));
            }
            (None, Some(Value::from_object(object)))
        }
        Accept::None => (None, None),
    };
    Some(Outcome::Parsed {
        body: fields::to_value(&body),
        file,
        files,
    })
}

/// The interceptor class a `FileInterceptor(...)` (and the others) call makes: the
/// container creates one per module that uses it, with that module's
/// `MULTER_MODULE_OPTIONS` (`undefined` when it imports no `MulterModule`).
pub struct Interceptor {
    options: Options,
    accept: Accept,
    release: Release,
}

impl Interceptor {
    /// `constructor(@Optional() @Inject(MULTER_MODULE_OPTIONS) options = {})`:
    /// `multer(applyDefaultLimits(mergeMulterOptions(options, localOptions)))`.
    pub fn construct(
        deps: &[Injected],
        local: &Given,
        accept: &Accept,
        release: Release,
    ) -> Result<Instance, Thrown> {
        let accept = accept.clone();
        let module = match deps.first() {
            None => Value::Undefined,
            Some(Injected::Value(value)) => value.clone(),
            Some(Injected::Object { .. }) => {
                return Err(Thrown::unsupported(
                    "`MULTER_MODULE_OPTIONS` that is an instance of a class".to_owned(),
                ));
            }
        };
        let module = read_given(&module, "`MULTER_MODULE_OPTIONS`").map_err(Thrown::unsupported)?;
        let options = merge(&module, local, release).map_err(Thrown::unsupported)?;
        Ok(Arc::new(Interceptor {
            options,
            accept,
            release,
        }))
    }

    /// multer over the request, then `req.body`, `req.file` and `req.files` as it left
    /// them.
    pub async fn apply(self: &Arc<Self>, request: &Request) -> Result<(), Thrown> {
        let head = request.head();
        let has_body =
            head.header("transfer-encoding").is_some() || head.header("content-length").is_some();
        let content_type = head.header("content-type");
        if !is_multipart(content_type.as_ref(), has_body) {
            return Ok(());
        }
        let Some(unread) = request.unread().cloned() else {
            return Err(Thrown::unsupported(
                "a multipart body that a body parser read before multer".to_owned(),
            ));
        };
        let payload = match unread.and_then(|unread| unread.take()) {
            None => Bytes::new(),
            Some(payload) => {
                self.read(payload, content_type.clone().unwrap_or_default())
                    .await?
            }
        };
        match run(
            content_type.as_ref(),
            has_body,
            &payload,
            &self.options,
            &self.accept,
            self.release,
        ) {
            Outcome::Skipped => Ok(()),
            Outcome::Failed(thrown) => Err(thrown),
            Outcome::Parsed { body, file, files } => {
                request.set_uploaded(body, file, files);
                Ok(())
            }
        }
    }
}

impl Interceptor {
    /// `req.pipe(busboy)`: the body, or as much of it as decides the outcome. Other
    /// requests run while it arrives.
    async fn read(
        self: &Arc<Self>,
        mut payload: Payload,
        content_type: JsString,
    ) -> Result<Bytes, Thrown> {
        let kept = Arc::new(Mutex::new(Bytes::new()));
        let promise = Promise::pending();
        let (this, keep, settle) = (Arc::clone(self), Arc::clone(&kept), Arc::clone(&promise));
        crate::io::spawn(
            async move {
                let read = payload
                    .read_while(|start| {
                        !decided(
                            &content_type,
                            start,
                            &this.options,
                            &this.accept,
                            this.release,
                        )
                    })
                    .await;
                (read, payload)
            },
            move |(read, payload)| {
                settle.settle(match read {
                    Ok(body) => {
                        *keep.lock().unwrap_or_else(PoisonError::into_inner) = body;
                        Ok(Value::Undefined)
                    }
                    // Nobody gets this: the connection ends with Node's own 400.
                    Err(Broken) => Err(Thrown::error("Request aborted")),
                });
                // The connection counts the body as being read until the handler ran: an
                // answer that waits for nothing else goes out, also to a client that has
                // closed its side.
                js::run_microtasks();
                drop(payload);
            },
        );
        js::await_value(Value::Promise(promise)).await?;
        let body = std::mem::take(&mut *kept.lock().unwrap_or_else(PoisonError::into_inner));
        Ok(body)
    }
}

/// The interceptor of the container's instance: `async intercept(context, next)`.
pub fn interceptor(this: Arc<Interceptor>) -> pipeline::Interceptor {
    pipeline::interceptor(move |context, next| {
        let (this, context) = (Arc::clone(&this), Arc::clone(context));
        Ok(js::async_fn(async move {
            this.apply(context.http_request()).await?;
            Ok(next.handle())
        }))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn media_types_are_multipart_as_type_is_reads_them() {
        let yes = |t: &str| is_multipart(Some(&JsString::from(t)), true);
        assert!(yes("multipart/form-data; boundary=x"));
        assert!(yes("Multipart/Mixed"));
        assert!(yes("  multipart/form-data  ;  boundary = \"a b\" "));
        assert!(!yes("multipart/form-data;"));
        assert!(!yes("multipart/form-data; boundary"));
        assert!(!yes("multipart/a+b+c"));
        assert!(yes("multipart/a+"));
        assert!(!yes("multipart/a+.b"));
        assert!(!yes("text/plain"));
        assert!(!yes(""));
        assert!(!is_multipart(
            Some(&JsString::from("multipart/form-data")),
            false
        ));
    }

    #[test]
    fn merged_limits_get_nests_defaults() {
        let local = Given {
            limits: Some(Some(vec![(
                JsString::from("fileSize"),
                Limit::Number(10.0),
            )])),
            ..Given::default()
        };
        let merged = merge(&Given::default(), &local, Release::CURRENT).unwrap();
        let keys: Vec<String> = merged
            .limits
            .iter()
            .map(|(k, _)| k.to_string_lossy())
            .collect();
        assert_eq!(
            keys,
            [
                "fileSize",
                "fieldNestingDepth",
                "fieldArrayIndexLimit",
                "parts"
            ]
        );
        assert_eq!(merged.limits[1].1, Limit::Number(5.0));
        let older = Release {
            from_12_6_1: true,
            from_12_7_0: false,
        };
        assert_eq!(
            merge(&Given::default(), &local, older).unwrap().limits[1].1,
            Limit::Number(32.0)
        );
        let bad = Given {
            limits: Some(Some(vec![(JsString::from("files"), Limit::Number(1.5))])),
            ..Given::default()
        };
        assert!(merge(&Given::default(), &bad, Release::CURRENT).is_err());
    }
}
