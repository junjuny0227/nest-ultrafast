//! Node's built-in objects and functions that translated code calls (M12 slice 5):
//! `Buffer` (an object with an internal byte array), `createHash`/`createHmac` of
//! `node:crypto` (a `Hash`/`Hmac` object), `randomBytes`, `timingSafeEqual`, the POSIX
//! `node:path` functions, `process.cwd()`, and `URL`/`URLSearchParams`
//! ([`super::url`]). Each runs as Node 26 does, ported from its `lib/` code, or is refused
//! (500 + log) where it is not reproduced: a hash algorithm or a value nest-ultrafast does
//! not model.
//!
//! Node's own errors (`ERR_INVALID_ARG_TYPE`, ...) are thrown with Node's text but not
//! marked exact: a handler can catch them and test them with `instanceof`; reading their
//! text is refused, since their `String()` (`TypeError [ERR_X]: ...`) is no
//! `name: message` the runtime models. `new URL()`'s `TypeError: Invalid URL` is exact.

use std::sync::{Arc, Mutex, PoisonError};

use super::buffer::{self, Encoding};
use super::{JsString, Object, TypeError, Value, inspect, path, url};
use crate::exception::{CaughtRead, Thrown};

/// The internal slot of a Node built-in object ([`Object::node_object`]).
#[derive(Clone, Debug)]
pub enum NodeObject {
    /// A `Buffer` (a `Uint8Array`): its bytes. Nothing translated code can call writes
    /// to one, so `subarray()` copies instead of sharing memory: no difference shows.
    Buffer(Vec<u8>),
    /// A `Hash` (`key: None`) or `Hmac` of `node:crypto`.
    Hash(Box<HashState>),
    /// A `URL` ([`super::url`]).
    Url(Box<url::UrlState>),
    /// A `URLSearchParams` ([`super::url`]).
    Params(Box<url::ParamsState>),
    /// A `Decimal` of Prisma (decimal.js) a query returned: the text its `toString()`
    /// and `toJSON()` give. It has own properties (`d`, `e`, `s`) and many methods,
    /// none of which is reproduced.
    Decimal(String),
    /// A `Uint8Array` (Prisma's `Bytes`): its bytes.
    Uint8Array(Vec<u8>),
    /// A `Sql` of Prisma (`@prisma/client-runtime-utils`, sql-template-tag): its own
    /// properties `values` and `strings`; `text`, `sql` and `statement` are getters.
    Sql(Box<SqlState>),
    /// An object of a package's runtime support that translated code only passes
    /// around and hands back to the package, which knows what `state` is (Prisma's
    /// interactive transaction client `tx`). Reading any of its properties is refused.
    Opaque(Opaque),
    /// A `Timeout` of `setTimeout()`/`setInterval()` ([`super::timers`]): its methods
    /// `hasRef`, `ref`, `unref`, `refresh`, `close`. Its many own properties
    /// (`_idleTimeout`, `_onTimeout`, ...), its primitive (an async id), JSON (a circular
    /// structure) and `util.inspect` form are not reproduced: refused.
    Timeout(Arc<super::timers::Timeout>),
    /// A luxon `DateTime` cron hands out (`job.nextDate()`, `cronTime.sendAt()`; the
    /// value is `packages/schedule/datetime.rs`'s): its `toString()`/`toJSON()` text and
    /// time value, fixed when it is made (a `DateTime` never changes). Its methods are
    /// the package call `luxon.dateTime`; its properties, other methods and
    /// `util.inspect` form are not reproduced: refused.
    DateTime(Box<LuxonDateTime>),
    /// A class as a value (`metadata.metatype`, [`class_value`]).
    Class(ClassValue),
}

/// The slot of a [`NodeObject::Class`]: `String` and other globals, or a class of the
/// application. Its name, `typeof`, identity and JSON are reproduced, the rest is refused.
#[derive(Clone, Debug)]
pub struct ClassValue {
    name: Arc<str>,
    /// For a class of the application, what `console.log` prints, when that is known.
    printed: Option<Option<Arc<str>>>,
}

impl ClassValue {
    pub fn application(&self) -> bool {
        self.printed.is_some()
    }

    /// `util.inspect(class)`, when it is known.
    pub fn text(&self) -> Option<String> {
        const PLAIN: &[&str] = &[
            "String", "Number", "Boolean", "Object", "Array", "Date", "Function", "Map", "Set",
            "Promise", "Symbol", "BigInt", "RegExp",
        ];
        match &self.printed {
            Some(printed) => printed.as_deref().map(str::to_owned),
            None => PLAIN
                .contains(&&*self.name)
                .then(|| format!("[Function: {}]", self.name)),
        }
    }
}

/// Whether `value` is a class ([`class_value`]).
pub fn is_class(value: &Value) -> bool {
    matches!(value, Value::Object(object) if matches!(object.borrow().node(), Some(NodeObject::Class(_))))
}

/// The class `name`, the same value each time: a global one, or with `printed`
/// ([`ClassValue::text`]) one of the application.
pub fn class_value(name: &str, printed: Option<Option<&str>>) -> Value {
    static CLASSES: Mutex<Vec<(ClassValue, Value)>> = Mutex::new(Vec::new());
    let mut classes = CLASSES.lock().unwrap_or_else(PoisonError::into_inner);
    let known = classes
        .iter()
        .find(|(class, _)| *class.name == *name && class.application() == printed.is_some());
    if let Some((_, value)) = known {
        return value.clone();
    }
    let class = ClassValue {
        name: Arc::from(name),
        printed: printed.map(|text| text.map(Arc::from)),
    };
    let value = Value::from_object(Object::node_object(NodeObject::Class(class.clone())));
    classes.push((class, value.clone()));
    value
}

/// The slot of a [`NodeObject::DateTime`].
#[derive(Clone)]
pub struct LuxonDateTime {
    /// `toISO()`: `None` for an invalid `DateTime` (luxon's `null`).
    pub iso: Option<String>,
    /// `toMillis()`/`valueOf()`: NaN when invalid.
    pub millis: f64,
    /// The package's own value.
    pub state: Arc<dyn std::any::Any + Send + Sync>,
}

impl std::fmt::Debug for LuxonDateTime {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("DateTime")
    }
}

impl LuxonDateTime {
    /// `toString()`: the ISO text, or `Invalid DateTime`.
    pub fn text(&self) -> &str {
        self.iso.as_deref().unwrap_or("Invalid DateTime")
    }
}

/// The state of a [`NodeObject::Opaque`] and what the object is, for messages.
#[derive(Clone)]
pub struct Opaque {
    pub what: &'static str,
    /// For an object the application may set properties of its own on (`client.userId =
    /// id`): reads those it was made with.
    pub members: Option<Members>,
    /// Gives one of those properties another value (`client.data = {}`); whether it may
    /// have one.
    pub assign: Option<Assign>,
    pub state: std::sync::Arc<dyn std::any::Any + Send + Sync>,
}

impl std::fmt::Debug for Opaque {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.what)
    }
}

/// The object of a package's runtime support that holds `state` ([`NodeObject::Opaque`]).
pub fn opaque_value(
    what: &'static str,
    state: std::sync::Arc<dyn std::any::Any + Send + Sync>,
) -> Value {
    Value::from_object(Object::node_object(NodeObject::Opaque(Opaque {
        what,
        members: None,
        assign: None,
        state,
    })))
}

/// `object.name` of an object of a package that the application may add properties to:
/// `None` when it has no such property, so that it is `undefined` until the application
/// sets it. A property that is not reproduced is an error.
pub type Members = fn(&Opaque, &str) -> Option<Result<Value, Thrown>>;

/// See [`Opaque::assign`].
pub type Assign = fn(&Opaque, &str, &Value) -> bool;

/// The same, for an object the application may set properties on ([`Opaque::members`]).
pub fn open_value(
    what: &'static str,
    state: std::sync::Arc<dyn std::any::Any + Send + Sync>,
    members: Members,
) -> Value {
    Value::from_object(Object::node_object(NodeObject::Opaque(Opaque {
        what,
        members: Some(members),
        assign: None,
        state,
    })))
}

/// The same with [`Opaque::assign`].
#[cfg(feature = "socketio")]
pub fn open_value_with(
    what: &'static str,
    state: std::sync::Arc<dyn std::any::Any + Send + Sync>,
    members: Members,
    assign: Assign,
) -> Value {
    Value::from_object(Object::node_object(NodeObject::Opaque(Opaque {
        what,
        members: Some(members),
        assign: Some(assign),
        state,
    })))
}

impl Opaque {
    /// Its state, when that is a `T`.
    pub fn state<T: Send + Sync + 'static>(&self) -> Option<std::sync::Arc<T>> {
        std::sync::Arc::clone(&self.state).downcast::<T>().ok()
    }
}

/// The state of `value` when it is an opaque object of type `T` ([`opaque_value`]).
pub fn opaque_of<T: Send + Sync + 'static>(value: &Value) -> Option<std::sync::Arc<T>> {
    let Value::Object(object) = value else {
        return None;
    };
    match object.borrow().node() {
        Some(NodeObject::Opaque(opaque)) => opaque.state(),
        _ => None,
    }
}

/// The fields of a Prisma `Sql`.
#[derive(Clone, Debug)]
pub struct SqlState {
    pub values: Vec<Value>,
    pub strings: Vec<String>,
}

impl SqlState {
    /// `new Sql(rawStrings, rawValues)`: a value that is a `Sql` itself is spliced in.
    pub fn new(raw_strings: &[String], raw_values: &[Value]) -> Result<SqlState, Thrown> {
        if raw_strings.len() != raw_values.len() + 1 {
            return Err(Thrown::exact_error(if raw_strings.is_empty() {
                "TypeError: Expected at least 1 string".to_owned()
            } else {
                format!(
                    "TypeError: Expected {} strings to have {} values",
                    raw_strings.len(),
                    raw_strings.len() - 1
                )
            }));
        }
        let mut values = Vec::new();
        let mut strings = vec![raw_strings[0].clone()];
        for (i, child) in raw_values.iter().enumerate() {
            let raw = &raw_strings[i + 1];
            match sql_of(child) {
                Some(child) => {
                    strings
                        .last_mut()
                        .expect("one string")
                        .push_str(&child.strings[0]);
                    for (k, value) in child.values.iter().enumerate() {
                        values.push(value.clone());
                        strings.push(child.strings[k + 1].clone());
                    }
                    strings.last_mut().expect("one string").push_str(raw);
                }
                None => {
                    values.push(child.clone());
                    strings.push(raw.clone());
                }
            }
        }
        Ok(SqlState { values, strings })
    }

    /// The `text` getter: the strings joined by `$1`, `$2`, ...
    pub fn text(&self) -> String {
        self.joined(|i| format!("${i}"))
    }

    fn joined(&self, placeholder: impl Fn(usize) -> String) -> String {
        let mut text = self.strings[0].clone();
        for (i, string) in self.strings.iter().enumerate().skip(1) {
            text.push_str(&placeholder(i));
            text.push_str(string);
        }
        text
    }
}

/// The `Sql` a value is, if it is one.
pub fn sql_of(value: &Value) -> Option<SqlState> {
    match value {
        Value::Object(object) => match object.borrow().node() {
            Some(NodeObject::Sql(state)) => Some((**state).clone()),
            _ => None,
        },
        _ => None,
    }
}

/// A Prisma `Sql` value.
pub fn sql_value(state: SqlState) -> Value {
    Value::from_object(Object::node_object(NodeObject::Sql(Box::new(state))))
}

/// `new Decimal(text)` of Prisma's decimal.js (precision 20, `toExpNeg` -7, `toExpPos`
/// 21) as its `toJSON()` prints it, for the text Postgres writes a `numeric` in (or a
/// JavaScript number's): digits with an optional sign, point and exponent, `NaN`,
/// `Infinity`. `None` for anything else and for a negative zero (whose `toJSON()` and
/// `toString()` differ; Postgres never writes one).
pub fn decimal_text(text: &str) -> Option<String> {
    if matches!(text, "NaN" | "Infinity" | "-Infinity") {
        return Some(text.to_owned());
    }
    let (negative, rest) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text.strip_prefix('+').unwrap_or(text)),
    };
    let (mantissa, exponent) = match rest.find(['e', 'E']) {
        Some(at) => (&rest[..at], rest[at + 1..].parse::<i64>().ok()?),
        None => (rest, 0),
    };
    let (int, frac) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    if int.is_empty() && frac.is_empty()
        || !int.bytes().chain(frac.bytes()).all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let digits: Vec<u8> = int.bytes().chain(frac.bytes()).collect();
    let Some(first) = digits.iter().position(|&d| d != b'0') else {
        return (!negative).then(|| "0".to_owned());
    };
    let last = digits.iter().rposition(|&d| d != b'0')?;
    let significant = std::str::from_utf8(&digits[first..=last]).ok()?;
    // The exponent of the first significant digit.
    let e = int.len() as i64 - first as i64 - 1 + exponent;
    let body = if e <= -7 || e >= 21 {
        let (head, tail) = significant.split_at(1);
        let point = if tail.is_empty() {
            String::new()
        } else {
            format!(".{tail}")
        };
        format!("{head}{point}e{}{}", if e < 0 { '-' } else { '+' }, e.abs())
    } else if e < 0 {
        format!("0.{}{significant}", "0".repeat((-e - 1) as usize))
    } else {
        let whole = (e + 1) as usize;
        if significant.len() <= whole {
            format!("{significant}{}", "0".repeat(whole - significant.len()))
        } else {
            format!("{}.{}", &significant[..whole], &significant[whole..])
        }
    };
    Some(if negative { format!("-{body}") } else { body })
}

/// A Prisma `Decimal` of `text` ([`decimal_text`]).
pub fn decimal(text: &str) -> Option<Value> {
    Some(Value::from_object(Object::node_object(
        NodeObject::Decimal(decimal_text(text)?),
    )))
}

/// A `Uint8Array` of `bytes`.
pub fn uint8_array(bytes: Vec<u8>) -> Value {
    Value::from_object(Object::node_object(NodeObject::Uint8Array(bytes)))
}

#[derive(Clone, Debug)]
pub struct HashState {
    algorithm: Algorithm,
    /// The key of an `Hmac`.
    key: Option<Vec<u8>>,
    data: Vec<u8>,
    finalized: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Algorithm {
    Md5,
    Sha1,
    Sha224,
    Sha256,
    Sha384,
    Sha512,
}

impl Algorithm {
    /// OpenSSL's names for the six digests (any letter case), as Node 26's `getHashes()`
    /// lists them; any other name is refused, since Node knows many more.
    fn named(name: &str) -> Option<Algorithm> {
        Some(match name.to_ascii_lowercase().as_str() {
            "md5" | "rsa-md5" | "md5withrsaencryption" | "ssl3-md5" => Algorithm::Md5,
            "sha1"
            | "sha-1"
            | "rsa-sha1"
            | "rsa-sha1-2"
            | "sha1withrsaencryption"
            | "ssl3-sha1" => Algorithm::Sha1,
            "sha224" | "sha-224" | "sha2-224" | "rsa-sha224" | "sha224withrsaencryption" => {
                Algorithm::Sha224
            }
            "sha256" | "sha-256" | "sha2-256" | "rsa-sha256" | "sha256withrsaencryption" => {
                Algorithm::Sha256
            }
            "sha384" | "sha-384" | "sha2-384" | "rsa-sha384" | "sha384withrsaencryption" => {
                Algorithm::Sha384
            }
            "sha512" | "sha-512" | "sha2-512" | "rsa-sha512" | "sha512withrsaencryption" => {
                Algorithm::Sha512
            }
            _ => return None,
        })
    }

    fn digest(self, key: Option<&[u8]>, data: &[u8]) -> Vec<u8> {
        use hmac::{Hmac, Mac};
        use sha2::Digest;
        fn mac<M: Mac + hmac::digest::KeyInit>(key: &[u8], data: &[u8]) -> Vec<u8> {
            let mut mac = <M as hmac::digest::KeyInit>::new_from_slice(key)
                .unwrap_or_else(|_| unreachable!("HMAC takes keys of any length"));
            mac.update(data);
            mac.finalize().into_bytes().to_vec()
        }
        match (self, key) {
            (Algorithm::Md5, None) => md5::Md5::digest(data).to_vec(),
            (Algorithm::Sha1, None) => sha1::Sha1::digest(data).to_vec(),
            (Algorithm::Sha224, None) => sha2::Sha224::digest(data).to_vec(),
            (Algorithm::Sha256, None) => sha2::Sha256::digest(data).to_vec(),
            (Algorithm::Sha384, None) => sha2::Sha384::digest(data).to_vec(),
            (Algorithm::Sha512, None) => sha2::Sha512::digest(data).to_vec(),
            (Algorithm::Md5, Some(key)) => mac::<Hmac<md5::Md5>>(key, data),
            (Algorithm::Sha1, Some(key)) => mac::<Hmac<sha1::Sha1>>(key, data),
            (Algorithm::Sha224, Some(key)) => mac::<Hmac<sha2::Sha224>>(key, data),
            (Algorithm::Sha256, Some(key)) => mac::<Hmac<sha2::Sha256>>(key, data),
            (Algorithm::Sha384, Some(key)) => mac::<Hmac<sha2::Sha384>>(key, data),
            (Algorithm::Sha512, Some(key)) => mac::<Hmac<sha2::Sha512>>(key, data),
        }
    }
}

/// A new `Buffer` holding `bytes`.
pub fn buffer(bytes: Vec<u8>) -> Value {
    Value::from_object(Object::node_object(NodeObject::Buffer(bytes)))
}

/// The bytes of `value` if it is a `Buffer`.
pub fn bytes_of(value: &Value) -> Option<Vec<u8>> {
    match value {
        Value::Object(object) => match object.borrow().node() {
            Some(NodeObject::Buffer(bytes)) => Some(bytes.clone()),
            _ => None,
        },
        _ => None,
    }
}

fn arg(args: &[Value], index: usize) -> Value {
    args.get(index).cloned().unwrap_or(Value::Undefined)
}

/// Node's description of a value in `ERR_INVALID_ARG_TYPE` (`determineSpecificType`).
fn received(value: &Value) -> String {
    let class = match value {
        Value::Undefined => return "Received undefined".to_owned(),
        Value::Null => return "Received null".to_owned(),
        Value::Bool(_) | Value::Number(_) => {
            let kind = match value {
                Value::Bool(_) => "boolean",
                _ => "number",
            };
            return format!(
                "Received type {kind} ({})",
                inspect::inspect(value).to_string_lossy()
            );
        }
        Value::String(text) => {
            let shown = if text.len() > 28 {
                let mut cut = JsString::from_units(text.units()[..25].to_vec());
                cut.push_str("...");
                cut
            } else {
                text.clone()
            };
            return if shown.units().contains(&u16::from(b'\'')) {
                let mut quoted = JsString::from("");
                super::json::quote(&shown, &mut quoted);
                format!("Received type string ({quoted})")
            } else {
                format!("Received type string ('{shown}')")
            };
        }
        Value::Array(_) => "Array".to_owned(),
        Value::Promise(_) => "Promise".to_owned(),
        Value::Observable(_) => "Observable".to_owned(),
        Value::Object(object) => {
            let named = value
                .get(&JsString::from("constructor"))
                .and_then(|made| made.get(&JsString::from("name")));
            let object = object.borrow();
            match named {
                Ok(Value::String(name)) if object.is_plain() && !name.is_empty() => {
                    name.to_string_lossy()
                }
                _ => object
                    .builtin_tag()
                    .map(|tag| tag.trim_start_matches("[object ").trim_end_matches(']'))
                    .or(object.class_name())
                    .unwrap_or("Object")
                    .to_owned(),
            }
        }
    };
    format!("Received an instance of {class}")
}

/// `ERR_INVALID_ARG_TYPE`: a `TypeError` with Node's wording, not marked exact.
pub(crate) fn invalid_arg_type(name: &str, expected: &str, value: &Value) -> Thrown {
    Thrown::error(format!(
        "TypeError [ERR_INVALID_ARG_TYPE]: The {name} must be {expected}. {}",
        received(value)
    ))
}

/// `validateString(value, name)`.
fn string_arg(value: &Value, name: &str) -> Result<JsString, Thrown> {
    match value {
        Value::String(text) => Ok(text.clone()),
        other => Err(invalid_arg_type(
            &format!("\"{name}\" argument"),
            "of type string",
            other,
        )),
    }
}

/// A string of `node:path`: Node works on UTF-16 code units, this port on Rust strings,
/// which only differ for lone surrogates (refused).
fn path_arg(value: &Value, name: &str) -> Result<String, Thrown> {
    let text = string_arg(value, name)?;
    String::from_utf16(text.units()).map_err(|_| {
        Thrown::unsupported(
            "a `node:path` function called with a string that holds a lone surrogate".to_owned(),
        )
    })
}

/// The byte count above which nest-ultrafast refuses to allocate (Node would allocate up
/// to its `kMaxLength` or fail with its own `RangeError`).
const MAX_ALLOCATION: f64 = (1u64 << 30) as f64;

/// The calls of Node's built-in functions; `None` for an id that is none of them.
pub fn function(id: &str, args: &[Value]) -> Option<Result<Value, Thrown>> {
    Some(match id {
        "crypto.createHash" => create_hash(args, false),
        "crypto.createHmac" => create_hash(args, true),
        "crypto.randomBytes" => random_bytes(args),
        "crypto.timingSafeEqual" => timing_safe_equal(args),
        "Buffer.from" => buffer_from(args),
        "Buffer.alloc" => buffer_alloc(args),
        "Buffer.concat" => buffer_concat(args),
        "Buffer.byteLength" => buffer_byte_length(args),
        "Buffer.isBuffer" => Ok(Value::Bool(bytes_of(&arg(args, 0)).is_some())),
        "process.cwd" => cwd().map(|cwd| Value::str(&cwd)),
        "fs.readFileSync" => read_file_sync(args),
        "module.path" => module_path(args),
        "new URL" => url::construct(args),
        "URL.canParse" => url::can_parse(args),
        "new URLSearchParams" => url::construct_params(args),
        _ => path_function(id.strip_prefix("path.")?, args),
    })
}

/// `fs.readFileSync(path)` (a Buffer) and `fs.readFileSync(path, encoding)` (a string):
/// the frontend lets only a string path and an encoding name (or `{ encoding }`) through.
/// A relative path is read from the working directory, as Node reads it. What the file
/// system answers instead (`ENOENT`, `EISDIR`, ...) is an error whose text, `errno`,
/// `code` and stack Node composes: not reproduced (docs/diagnostics.md).
fn read_file_sync(args: &[Value]) -> Result<Value, Thrown> {
    let path = path_arg(&arg(args, 0), "path")?;
    if path.contains('\0') {
        return Err(Thrown::error(format!(
            "TypeError [ERR_INVALID_ARG_VALUE]: The argument 'path' must be a string, Uint8Array, or URL without null bytes. Received {path:?}"
        )));
    }
    let encoding = match arg(args, 1) {
        Value::String(name) => Some(name),
        Value::Object(object) => match object.borrow().get(&JsString::from("encoding")) {
            Some(Value::String(name)) => Some(name.clone()),
            _ => None,
        },
        _ => None,
    };
    let bytes = std::fs::read(&path)
        .map_err(|error| Thrown::error(format!("Error: {error} (reading {path})")))?;
    match encoding {
        None => Ok(buffer(bytes)),
        Some(name) => {
            let encoding = buffer::encoding_ops(&name).ok_or_else(|| unknown_encoding(&name))?;
            Ok(Value::String(buffer::slice(&bytes, encoding)))
        }
    }
}

/// The path of a compiled module of the application (`__filename`, `__dirname`,
/// `fileURLToPath(import.meta.url)`, `import.meta.filename`/`dirname`): Node's is where
/// `nest build` wrote it, relative to the application's directory, which the binary
/// finds as its own directory's parent (`dist/app`), like the paths of package options.
fn module_path(args: &[Value]) -> Result<Value, Thrown> {
    let relative = path_arg(&arg(args, 0), "path")?;
    Ok(Value::str(
        &crate::packages::FsPath::app(&relative).resolve(),
    ))
}

/// `process.cwd()`
fn cwd() -> Result<String, Thrown> {
    std::env::current_dir()
        .map_err(|error| {
            Thrown::unsupported(format!(
                "process.cwd() without a working directory ({error})"
            ))
        })
        .and_then(|dir| {
            dir.into_os_string().into_string().map_err(|_| {
                Thrown::unsupported(
                    "process.cwd() of a directory whose name is not UTF-8".to_owned(),
                )
            })
        })
}

/// A Node built-in method called on `this`, a Node built-in object (`buf.toString()`,
/// `hash.update()`, `url.toString()`, `params.get()`).
pub fn method(name: &str, this: &Value, args: &[Value], callee: &str) -> Result<Value, Thrown> {
    let Value::Object(object) = this else {
        unreachable!("called with a Node built-in object");
    };
    let timeout = match object.borrow().node() {
        Some(NodeObject::Timeout(timeout)) => Some(Arc::clone(timeout)),
        _ => None,
    };
    if let Some(timeout) = timeout {
        return match super::timers::method(name, &timeout, this) {
            Some(outcome) => outcome,
            None => Err(Thrown::unsupported(format!("`{name}()` of a `Timeout`"))),
        };
    }
    // Held for the whole `match`.
    let borrowed = object.borrow();
    let kind = match borrowed.node() {
        Some(NodeObject::Buffer(bytes)) => Kind::Buffer(bytes.clone()),
        Some(NodeObject::Hash(_)) => Kind::Hash,
        Some(NodeObject::Url(_)) => Kind::Url,
        Some(NodeObject::Params(_)) => Kind::Params,
        Some(NodeObject::Timeout(_)) => unreachable!("handled above"),
        Some(
            NodeObject::Decimal(_)
            | NodeObject::Uint8Array(_)
            | NodeObject::Sql(_)
            | NodeObject::Opaque(_)
            | NodeObject::DateTime(_)
            | NodeObject::Class(_),
        ) => {
            return Err(Thrown::unsupported(format!(
                "`{name}()` of a {}",
                what(&borrowed)
            )));
        }
        None => unreachable!("called with a Node built-in object"),
    };
    drop(borrowed);
    let ported = match kind {
        Kind::Buffer(bytes) => buffer_method(name, &bytes, args)?,
        Kind::Hash => hash_method(name, object, args)?,
        Kind::Url => url::url_method(name, object)?,
        Kind::Params => url::params_method(name, object, args)?,
    };
    if let Some(value) = ported {
        return Ok(value);
    }
    let names = names_of(&object.borrow());
    if names.contains(&name) || OBJECT_PROTOTYPE.contains(&name) {
        return Err(Thrown::unsupported(format!(
            "`{name}()` of a {}",
            what(&object.borrow())
        )));
    }
    Err(TypeError(format!("{callee} is not a function")).into())
}

enum Kind {
    Buffer(Vec<u8>),
    Hash,
    Url,
    Params,
}

/// What the object is, for messages.
fn what(object: &Object) -> &'static str {
    match object.node() {
        Some(NodeObject::Buffer(_)) => "`Buffer`",
        Some(NodeObject::Hash(state)) if state.key.is_some() => "`Hmac` of node:crypto",
        Some(NodeObject::Hash(_)) => "`Hash` of node:crypto",
        Some(NodeObject::Url(_)) => "`URL`",
        Some(NodeObject::Params(_)) => "`URLSearchParams`",
        Some(NodeObject::Decimal(_)) => "Prisma `Decimal`",
        Some(NodeObject::Uint8Array(_)) => "`Uint8Array`",
        Some(NodeObject::Sql(_)) => "Prisma `Sql`",
        Some(NodeObject::Opaque(opaque)) => opaque.what,
        Some(NodeObject::Timeout(_)) => "`Timeout`",
        Some(NodeObject::DateTime(_)) => "luxon `DateTime`",
        Some(NodeObject::Class(_)) => "class",
        None => "value",
    }
}

const OBJECT_PROTOTYPE: &[&str] = &[
    "constructor",
    "hasOwnProperty",
    "isPrototypeOf",
    "propertyIsEnumerable",
    "toLocaleString",
    "toString",
    "valueOf",
    "__proto__",
    "__defineGetter__",
    "__defineSetter__",
    "__lookupGetter__",
    "__lookupSetter__",
];

/// The names of `Buffer.prototype`, `Uint8Array.prototype` and `%TypedArray%.prototype`
/// besides `length`, `byteLength` and `constructor` (Node 26).
const BUFFER_NAMES: &[&str] = &[
    "BYTES_PER_ELEMENT",
    "asciiSlice",
    "asciiWrite",
    "at",
    "base64Slice",
    "base64Write",
    "base64urlSlice",
    "base64urlWrite",
    "buffer",
    "byteOffset",
    "compare",
    "copy",
    "copyWithin",
    "entries",
    "equals",
    "every",
    "fill",
    "filter",
    "find",
    "findIndex",
    "findLast",
    "findLastIndex",
    "forEach",
    "hexSlice",
    "hexWrite",
    "includes",
    "indexOf",
    "inspect",
    "join",
    "keys",
    "lastIndexOf",
    "latin1Slice",
    "latin1Write",
    "map",
    "offset",
    "parent",
    "readBigInt64BE",
    "readBigInt64LE",
    "readBigUInt64BE",
    "readBigUInt64LE",
    "readBigUint64BE",
    "readBigUint64LE",
    "readDoubleBE",
    "readDoubleLE",
    "readFloatBE",
    "readFloatLE",
    "readInt16BE",
    "readInt16LE",
    "readInt32BE",
    "readInt32LE",
    "readInt8",
    "readIntBE",
    "readIntLE",
    "readUInt16BE",
    "readUInt16LE",
    "readUInt32BE",
    "readUInt32LE",
    "readUInt8",
    "readUIntBE",
    "readUIntLE",
    "readUint16BE",
    "readUint16LE",
    "readUint32BE",
    "readUint32LE",
    "readUint8",
    "readUintBE",
    "readUintLE",
    "reduce",
    "reduceRight",
    "reverse",
    "set",
    "setFromBase64",
    "setFromHex",
    "slice",
    "some",
    "sort",
    "subarray",
    "swap16",
    "swap32",
    "swap64",
    "toBase64",
    "toHex",
    "toJSON",
    "toLocaleString",
    "toReversed",
    "toSorted",
    "toString",
    "ucs2Slice",
    "ucs2Write",
    "utf8Slice",
    "utf8Write",
    "values",
    "with",
    "write",
    "writeBigInt64BE",
    "writeBigInt64LE",
    "writeBigUInt64BE",
    "writeBigUInt64LE",
    "writeBigUint64BE",
    "writeBigUint64LE",
    "writeDoubleBE",
    "writeDoubleLE",
    "writeFloatBE",
    "writeFloatLE",
    "writeInt16BE",
    "writeInt16LE",
    "writeInt32BE",
    "writeInt32LE",
    "writeInt8",
    "writeIntBE",
    "writeIntLE",
    "writeUInt16BE",
    "writeUInt16LE",
    "writeUInt32BE",
    "writeUInt32LE",
    "writeUInt8",
    "writeUIntBE",
    "writeUIntLE",
    "writeUint16BE",
    "writeUint16LE",
    "writeUint32BE",
    "writeUint32LE",
    "writeUint8",
    "writeUintBE",
    "writeUintLE",
];
const URL_NAMES: &[&str] = &[
    "hash",
    "host",
    "hostname",
    "href",
    "origin",
    "password",
    "pathname",
    "port",
    "protocol",
    "search",
    "searchParams",
    "toJSON",
    "toString",
    "username",
];
const PARAMS_NAMES: &[&str] = &[
    "append", "delete", "entries", "forEach", "get", "getAll", "has", "keys", "set", "size",
    "sort", "toString", "values",
];

fn names_of(object: &Object) -> &'static [&'static str] {
    match object.node() {
        Some(NodeObject::Buffer(_)) => BUFFER_NAMES,
        Some(NodeObject::Url(_)) => URL_NAMES,
        Some(NodeObject::Params(_)) => PARAMS_NAMES,
        _ => &[],
    }
}

/// `object.key` of a Node built-in object (no own properties here) or of a caught
/// error reached as a value (`result.reason` of `Promise.allSettled()`): `None` for
/// anything else.
pub fn property(object: &Object, key: &JsString) -> Option<Result<Value, Thrown>> {
    if let Some(thrown) = object.thrown() {
        let read = match key.to_string_lossy().as_str() {
            "message" => CaughtRead::Message,
            "name" => CaughtRead::Name,
            // An own property of an error whose properties are reproduced (Prisma's).
            other if thrown.fields().is_some() => {
                return Some(
                    thrown
                        .fields()
                        .and_then(|fields| crate::exception::own_field(fields, other))
                        .ok_or_else(|| {
                            Thrown::unsupported(format!(
                                "reading `{other}` of a caught error, which is none of its own enumerable properties"
                            ))
                        }),
                );
            }
            other => {
                return Some(Err(Thrown::unsupported(format!(
                    "reading `{other}` of a caught error held in a value"
                ))));
            }
        };
        return Some(thrown.read(read));
    }
    if let Some(function) = object.function() {
        return Some(function.property(key));
    }
    let node = object.node()?;
    let name = key.to_string_lossy();
    if let NodeObject::Opaque(opaque) = node
        && let Some(members) = opaque.members
    {
        return Some(members(opaque, &name).unwrap_or(Ok(Value::Undefined)));
    }
    let value = match node {
        NodeObject::Buffer(bytes) => {
            if name == "length" || name == "byteLength" {
                Some(Value::Number(bytes.len() as f64))
            } else {
                key.array_index().map(|index| {
                    bytes
                        .get(index as usize)
                        .map_or(Value::Undefined, |&b| Value::Number(f64::from(b)))
                })
            }
        }
        NodeObject::Uint8Array(bytes) if name == "length" || name == "byteLength" => {
            Some(Value::Number(bytes.len() as f64))
        }
        NodeObject::Uint8Array(bytes) if key.array_index().is_some() => Some(
            key.array_index()
                .and_then(|index| bytes.get(index as usize))
                .map_or(Value::Undefined, |&b| Value::Number(f64::from(b))),
        ),
        NodeObject::Class(class) if name == "name" => Some(Value::str(&class.name)),
        NodeObject::Hash(_)
        | NodeObject::Decimal(_)
        | NodeObject::Class(_)
        | NodeObject::Uint8Array(_)
        | NodeObject::Opaque(_)
        | NodeObject::Timeout(_)
        | NodeObject::DateTime(_) => {
            return Some(Err(Thrown::unsupported(format!(
                "reading `{name}` of a {}",
                what(object)
            ))));
        }
        NodeObject::Sql(state) => match name.as_str() {
            "values" => Some(Value::array(state.values.clone())),
            "strings" => Some(Value::array(
                state.strings.iter().map(|s| Value::str(s)).collect(),
            )),
            "text" => Some(Value::str(&state.text())),
            "sql" => Some(Value::str(&state.joined(|_| "?".to_owned()))),
            "statement" => Some(Value::str(&state.joined(|i| format!(":{i}")))),
            "inspect" | "constructor" => {
                return Some(Err(Thrown::unsupported(format!(
                    "reading `{name}` of a Prisma `Sql`"
                ))));
            }
            _ => None,
        },
        NodeObject::Url(state) => url::url_property(state, &name),
        NodeObject::Params(state) => (name == "size").then(|| Value::Number(state.len() as f64)),
    };
    Some(match value {
        Some(value) => Ok(value),
        None if names_of(object).contains(&name.as_str())
            || OBJECT_PROTOTYPE.contains(&name.as_str()) =>
        {
            Err(Thrown::unsupported(format!(
                "reading `{name}` of a {} as a value (V8 answers the built-in function)",
                what(object)
            )))
        }
        None => Ok(Value::Undefined),
    })
}

/// `ToString` of a Node built-in object: `buf.toString()` (UTF-8), `url.href`,
/// `params.toString()`; a `Hash` is `[object Object]`.
pub fn to_string(object: &Object) -> Option<JsString> {
    Some(match object.node()? {
        NodeObject::Buffer(bytes) => buffer::slice(bytes, Encoding::Utf8),
        NodeObject::Hash(_) => JsString::from("[object Object]"),
        NodeObject::Url(state) => JsString::from(state.href()),
        NodeObject::Params(state) => JsString::from(state.serialize().as_str()),
        NodeObject::Decimal(text) => JsString::from(text.as_str()),
        NodeObject::Sql(_) | NodeObject::Opaque(_) => JsString::from("[object Object]"),
        // Its primitive (`[Symbol.toPrimitive]`, the async id): refused by `ToString`
        // before it gets here.
        NodeObject::Timeout(_) => return None,
        // (Of the application: refused by `ToString` before it gets here.)
        NodeObject::Class(class) => {
            JsString::from(format!("function {}() {{ [native code] }}", class.name).as_str())
        }
        // luxon's `toString()`: `toISO()`, or `Invalid DateTime`.
        NodeObject::DateTime(dt) => JsString::from(dt.text()),
        // `%TypedArray%.prototype.toString` is `join()`.
        NodeObject::Uint8Array(bytes) => JsString::from(
            bytes
                .iter()
                .map(u8::to_string)
                .collect::<Vec<_>>()
                .join(",")
                .as_str(),
        ),
    })
}

/// What `JSON.stringify` writes for a Node built-in object (its `toJSON()`): a
/// `Buffer` is `{ type: 'Buffer', data: [...] }`, a `URL` its href, `URLSearchParams`
/// `{}`; a `Hash` (a stream with many own properties) is refused.
pub fn to_json(object: &Object) -> Option<Result<Value, Thrown>> {
    if object.request().is_some() {
        return Some(Err(Thrown::unsupported(
            "the request object in JSON (a circular structure in Node)".to_owned(),
        )));
    }
    // A function is nothing in JSON.
    if object.function().is_some() {
        return Some(Ok(Value::Undefined));
    }
    Some(match object.node()? {
        NodeObject::Buffer(bytes) => Ok(buffer_json(bytes)),
        NodeObject::Hash(_) | NodeObject::Opaque(_) | NodeObject::Timeout(_) => {
            Err(Thrown::unsupported(format!("a {} in JSON", what(object))))
        }
        NodeObject::Url(state) => Ok(Value::str(&state.href())),
        NodeObject::Params(_) => Ok(Value::from_object(Object::new())),
        NodeObject::Decimal(text) => Ok(Value::str(text)),
        // luxon's `toJSON()`: `toISO()` (`null` when invalid).
        NodeObject::DateTime(dt) => Ok(dt.iso.as_deref().map_or(Value::Null, Value::str)),
        NodeObject::Class(_) => Ok(Value::Undefined),
        // Its own enumerable properties.
        NodeObject::Sql(state) => Ok(Value::object(vec![
            ("values", Value::array(state.values.clone())),
            (
                "strings",
                Value::array(state.strings.iter().map(|s| Value::str(s)).collect()),
            ),
        ])),
        // A `Uint8Array` has no `toJSON()`: its indices are its enumerable properties.
        NodeObject::Uint8Array(bytes) => {
            let mut out = Object::new();
            for (index, &b) in bytes.iter().enumerate() {
                out.set(
                    JsString::from(index.to_string().as_str()),
                    Value::Number(f64::from(b)),
                );
            }
            Ok(Value::from_object(out))
        }
    })
}

fn buffer_json(bytes: &[u8]) -> Value {
    Value::object(vec![
        ("type", Value::str("Buffer")),
        (
            "data",
            Value::array(bytes.iter().map(|&b| Value::Number(f64::from(b))).collect()),
        ),
    ])
}

/// `util.inspect` of a `Buffer` (`<Buffer 68 69>`, at most 50 bytes) or a class.
pub fn inspected(object: &Object) -> Option<String> {
    if let Some(NodeObject::Class(class)) = object.node() {
        return class.text();
    }
    let Some(NodeObject::Buffer(bytes)) = object.node() else {
        return None;
    };
    let shown: Vec<String> = bytes.iter().take(50).map(|b| format!("{b:02x}")).collect();
    let mut out = format!("<Buffer {}", shown.join(" "));
    if bytes.len() > 50 {
        let more = bytes.len() - 50;
        out.push_str(&format!(
            " ... {more} more byte{}",
            if more > 1 { "s" } else { "" }
        ));
    }
    out.push('>');
    Some(out)
}

/// Why `console.log` cannot print `value` as Node would: a `URL`, `URLSearchParams` or
/// `Hash` anywhere in it (their `util.inspect` forms are not ported), or a caught error
/// below the top level.
pub fn unprintable(value: &Value) -> Option<String> {
    let mut seen = std::collections::HashSet::new();
    // The values still to look at, the next one last; no recursion (a request decides how
    // deep a value it logs nests).
    let mut rest = vec![(value.clone(), true)];
    while let Some((value, top)) = rest.pop() {
        let Some(address) = value.address() else {
            continue;
        };
        if !seen.insert(address) {
            continue;
        }
        let from = rest.len();
        match &value {
            Value::Array(items) => {
                rest.extend(items.borrow().iter().map(|item| (item.clone(), false)));
            }
            Value::Object(object) => {
                let object = object.borrow();
                if object.thrown().is_some() && !top {
                    return Some("printing a caught error inside another value".to_owned());
                }
                if object.request().is_some() {
                    return Some("printing the request object".to_owned());
                }
                if object.function().is_some_and(|f| f.text().is_none()) {
                    return Some("printing a function".to_owned());
                }
                if object.injected_instance().is_some() {
                    return Some("printing an object nest-ultrafast holds by reference (an injected instance, a TypeORM query builder): its fields are not reproduced".to_owned());
                }
                // An object a package keeps for the application (a TypeORM find
                // operator, an entity class where `entities` lists it): Node prints
                // fields of it (Symbol values, the class itself) it does not have.
                if object
                    .class_name()
                    .is_some_and(|name| name.starts_with('\u{0}'))
                {
                    return Some("printing a value a package holds for the application (TypeORM's find operators and entity classes): its Symbol-valued and function fields are not reproduced".to_owned());
                }
                if let Some(node) = object.node()
                    && !matches!(node, NodeObject::Buffer(_))
                    && !matches!(node, NodeObject::Class(class) if class.text().is_some())
                {
                    return Some(format!("printing a {}", what(&object)));
                }
                rest.extend(object.entries().map(|(_, item)| (item.clone(), false)));
                if let Some(table) = object.collection() {
                    let held = table.entries().flat_map(|(key, item)| [key, item]);
                    rest.extend(held.map(|item| (item.clone(), false)));
                }
            }
            _ => {}
        }
        rest[from..].reverse();
    }
    None
}

// --- Buffer -------------------------------------------------------------------------

/// `Buffer.from(value, encodingOrOffset)`
fn buffer_from(args: &[Value]) -> Result<Value, Thrown> {
    let encoding = match arg(args, 1) {
        Value::String(name) if !name.is_empty() && !name.eq_str("utf8") => {
            // (Only a string is decoded with it.)
            match arg(args, 0) {
                Value::String(_) => {
                    buffer::encoding_ops(&name).ok_or_else(|| unknown_encoding(&name))?
                }
                _ => Encoding::Utf8,
            }
        }
        _ => Encoding::Utf8,
    };
    to_bytes(&arg(args, 0), encoding).map(buffer)
}

/// The bytes of `Buffer.from(value)`; `encoding` is that of a string.
pub(crate) fn to_bytes(value: &Value, encoding: Encoding) -> Result<Vec<u8>, Thrown> {
    let object = match value {
        Value::String(text) if text.is_empty() => return Ok(Vec::new()),
        Value::String(text) => return Ok(buffer::write(text, encoding)),
        Value::Array(items) => {
            let items: Vec<Value> = items.borrow().clone();
            return items
                .iter()
                .map(|item| Ok(to_uint8(item.to_number()?)))
                .collect();
        }
        Value::Object(object) => object,
        _ => return Err(not_bytes(value)),
    };
    {
        let object = object.borrow();
        match object.node() {
            Some(NodeObject::Buffer(bytes) | NodeObject::Uint8Array(bytes)) => {
                return Ok(bytes.clone());
            }
            Some(_) => {
                return Err(Thrown::unsupported(format!(
                    "`Buffer.from()` of a {}",
                    what(&object)
                )));
            }
            None if object.date_value().is_some() => {
                // `value[Symbol.toPrimitive]('string')`
                drop(object);
                return Ok(buffer::write(&value.to_js_string()?, encoding));
            }
            None if object.has_null_prototype()
                || object.function().is_some()
                || object.thrown().is_some()
                || !object.own_properties_known() =>
            {
                return Err(Thrown::unsupported(
                    "`Buffer.from()` of an object that is no plain one".to_owned(),
                ));
            }
            // Those have none of the properties that are looked for.
            None if object.collection().is_some() || object.cursor().is_some() => {
                drop(object);
                return Err(not_bytes(value));
            }
            None => {}
        }
    }
    let own = |key: &str| super::get(value, key);
    match own("valueOf")? {
        Value::Undefined => {}
        Value::Null | Value::Bool(false) | Value::Number(0.0) => {}
        Value::String(text) if text.is_empty() => return Ok(Vec::new()),
        _ => return Err(TypeError("value.valueOf is not a function".to_owned()).into()),
    }
    // `fromObject()`
    match own("length")? {
        Value::Undefined => {}
        Value::Number(length) => {
            if length > MAX_ALLOCATION {
                return Err(Thrown::unsupported(format!("a Buffer of {length} bytes")));
            }
            // (`NaN` and what is below 0 are 0.)
            return (0..length as usize)
                .map(|index| {
                    let item = super::get(value, &index.to_string())?;
                    Ok(to_uint8(item.to_number()?))
                })
                .collect();
        }
        _ => return Ok(Vec::new()),
    }
    if matches!(own("type")?, Value::String(name) if name.eq_str("Buffer"))
        && let data @ Value::Array(_) = own("data")?
    {
        return to_bytes(&data, encoding);
    }
    Err(not_bytes(value))
}

/// What `Buffer.from(value)` throws.
fn not_bytes(value: &Value) -> Thrown {
    Thrown::node_error(
        "TypeError",
        "ERR_INVALID_ARG_TYPE",
        &format!(
            "The first argument must be of type string or an instance of Buffer, ArrayBuffer, or Array or an Array-like Object. {}",
            received(value)
        ),
    )
}

/// `ToUint8`: what a `Uint8Array` stores for a number.
fn to_uint8(n: f64) -> u8 {
    if !n.is_finite() {
        return 0;
    }
    (n.trunc().rem_euclid(256.0)) as u8
}

fn unknown_encoding(name: &JsString) -> Thrown {
    Thrown::error(format!(
        "TypeError [ERR_UNKNOWN_ENCODING]: Unknown encoding: {name}"
    ))
}

/// `validateNumber(value, name, min, max)`
fn number_in(value: &Value, name: &str, min: f64, max: f64) -> Result<f64, Thrown> {
    let Value::Number(n) = value else {
        return Err(invalid_arg_type(
            &format!("\"{name}\" argument"),
            "of type number",
            value,
        ));
    };
    if *n < min || *n > max || n.is_nan() {
        return Err(Thrown::error(format!(
            "RangeError [ERR_OUT_OF_RANGE]: The value of \"{name}\" is out of range. It must be >= {min} && <= {max}. Received {}",
            super::number::to_string(*n)
        )));
    }
    Ok(*n)
}

/// `Buffer.alloc(size, fill, encoding)`
fn buffer_alloc(args: &[Value]) -> Result<Value, Thrown> {
    let size = number_in(&arg(args, 0), "size", 0.0, 9_007_199_254_740_991.0)?;
    if size > MAX_ALLOCATION {
        return Err(Thrown::unsupported(format!("a Buffer of {size} bytes")));
    }
    let size = size as usize;
    let fill = arg(args, 1);
    let bytes = match &fill {
        Value::Undefined => vec![0; size],
        Value::Number(n) => vec![to_uint8(*n); size],
        Value::String(text) if size == 0 => {
            let _ = text;
            Vec::new()
        }
        Value::String(text) => {
            let encoding = match arg(args, 2) {
                Value::Undefined => Encoding::Utf8,
                Value::String(name) => {
                    buffer::encoding_ops(&name).ok_or_else(|| unknown_encoding(&name))?
                }
                _ => {
                    return Err(Thrown::unsupported(
                        "`Buffer.alloc()` with an encoding that is no string".to_owned(),
                    ));
                }
            };
            let pattern = if text.is_empty() {
                vec![0]
            } else {
                buffer::write(text, encoding)
            };
            if pattern.is_empty() {
                return Err(Thrown::unsupported(
                    "`Buffer.alloc()` with a fill that encodes to no bytes".to_owned(),
                ));
            }
            pattern.iter().copied().cycle().take(size).collect()
        }
        _ => {
            return Err(Thrown::unsupported(
                "`Buffer.alloc()` with a fill that is no number or string".to_owned(),
            ));
        }
    };
    Ok(buffer(bytes))
}

/// `Buffer.concat(list, totalLength)`
fn buffer_concat(args: &[Value]) -> Result<Value, Thrown> {
    let list = arg(args, 0);
    let Value::Array(items) = &list else {
        return Err(invalid_arg_type(
            "\"list\" argument",
            "an instance of Array",
            &list,
        ));
    };
    let items: Vec<Value> = items.borrow().clone();
    let mut parts = Vec::with_capacity(items.len());
    for (i, item) in items.iter().enumerate() {
        match bytes_of(item) {
            Some(bytes) => parts.push(bytes),
            None => {
                return Err(invalid_arg_type(
                    &format!("\"list[{i}]\" argument"),
                    "an instance of Buffer or Uint8Array",
                    item,
                ));
            }
        }
    }
    let mut bytes: Vec<u8> = parts.concat();
    match arg(args, 1) {
        Value::Undefined => {}
        length => {
            if items.is_empty() {
                return Ok(buffer(Vec::new()));
            }
            let n = number_in(&length, "length", 0.0, 9_007_199_254_740_991.0)?;
            if n.trunc() != n {
                return Err(Thrown::error(format!(
                    "RangeError [ERR_OUT_OF_RANGE]: The value of \"length\" is out of range. It must be an integer. Received {}",
                    super::number::to_string(n)
                )));
            }
            if n > MAX_ALLOCATION {
                return Err(Thrown::unsupported(format!("a Buffer of {n} bytes")));
            }
            bytes.resize(n as usize, 0);
        }
    }
    Ok(buffer(bytes))
}

/// `Buffer.byteLength(string, encoding)`
fn buffer_byte_length(args: &[Value]) -> Result<Value, Thrown> {
    let value = arg(args, 0);
    let Value::String(text) = &value else {
        return match bytes_of(&value) {
            Some(bytes) => Ok(Value::Number(bytes.len() as f64)),
            None => Err(invalid_arg_type(
                "\"string\" argument",
                "of type string or an instance of Buffer or ArrayBuffer",
                &value,
            )),
        };
    };
    if text.is_empty() {
        return Ok(Value::Number(0.0));
    }
    let encoding = arg(args, 1);
    let encoding =
        if !encoding.truthy() || matches!(&encoding, Value::String(s) if s.eq_str("utf8")) {
            Encoding::Utf8
        } else if matches!(&encoding, Value::String(s) if s.eq_str("ascii")) {
            Encoding::Ascii
        } else {
            // `getEncodingOps(encoding)` (`encoding += ''`); an unknown one counts as UTF-8.
            buffer::encoding_ops(&encoding.to_js_string()?).unwrap_or(Encoding::Utf8)
        };
    Ok(Value::Number(buffer::byte_length(text, encoding) as f64))
}

/// `adjustOffset(offset, length)` of `subarray`.
fn adjust_offset(offset: &Value, len: usize) -> Result<usize, Thrown> {
    let n = offset.to_number()?.trunc();
    let len_f = len as f64;
    Ok(if n == 0.0 || n.is_nan() {
        0
    } else if n < 0.0 {
        (n + len_f).max(0.0) as usize
    } else if n < len_f {
        n as usize
    } else {
        len
    })
}

fn buffer_method(name: &str, bytes: &[u8], args: &[Value]) -> Result<Option<Value>, Thrown> {
    let len = bytes.len();
    Ok(Some(match name {
        "toString" => {
            if args.is_empty() {
                return Ok(Some(Value::String(buffer::slice(bytes, Encoding::Utf8))));
            }
            let start = match arg(args, 1) {
                Value::Undefined => 0,
                start => {
                    let n = start.to_number()?;
                    if n <= 0.0 {
                        0
                    } else if n >= len as f64 {
                        return Ok(Some(Value::str("")));
                    } else {
                        n.trunc() as usize
                    }
                }
            };
            let end = match arg(args, 2) {
                Value::Undefined => len,
                end => {
                    let n = end.to_number()?;
                    if n > len as f64 {
                        len
                    } else if n.is_nan() || n < 0.0 {
                        0
                    } else {
                        n.trunc() as usize
                    }
                }
            };
            if end <= start {
                return Ok(Some(Value::str("")));
            }
            let encoding = match arg(args, 0) {
                Value::Undefined => Encoding::Utf8,
                encoding => {
                    let name = encoding.to_js_string()?;
                    buffer::encoding_ops(&name).ok_or_else(|| unknown_encoding(&name))?
                }
            };
            Value::String(buffer::slice(&bytes[start..end], encoding))
        }
        "toJSON" => buffer_json(bytes),
        "equals" => {
            let other = arg(args, 0);
            match bytes_of(&other) {
                Some(other) => Value::Bool(other == bytes),
                None => {
                    return Err(invalid_arg_type(
                        "\"otherBuffer\" argument",
                        "an instance of Buffer or Uint8Array",
                        &other,
                    ));
                }
            }
        }
        "subarray" | "slice" => {
            let start = adjust_offset(&arg(args, 0), len)?;
            let end = match arg(args, 1) {
                Value::Undefined => len,
                end => adjust_offset(&end, len)?,
            };
            buffer(if end > start {
                bytes[start..end].to_vec()
            } else {
                Vec::new()
            })
        }
        _ => match read_int(name) {
            Some((size, signed, little)) => read(bytes, &arg(args, 0), size, signed, little)?,
            None => return Ok(None),
        },
    }))
}

/// The integer readers: `readUInt32BE` = 4 bytes, unsigned, big-endian (and the
/// `readUint*` aliases).
fn read_int(name: &str) -> Option<(usize, bool, bool)> {
    let rest = name.strip_prefix("read")?;
    let (signed, rest) = match rest
        .strip_prefix("UInt")
        .or_else(|| rest.strip_prefix("Uint"))
    {
        Some(rest) => (false, rest),
        None => (true, rest.strip_prefix("Int")?),
    };
    Some(match rest {
        "8" => (1, signed, false),
        "16LE" => (2, signed, true),
        "16BE" => (2, signed, false),
        "32LE" => (4, signed, true),
        "32BE" => (4, signed, false),
        _ => return None,
    })
}

/// `readUInt32BE(offset = 0)` and its kin: `validateNumber(offset)`, then `buf[offset]`
/// and `buf[offset + size - 1]` must exist (an integer offset in range).
fn read(
    bytes: &[u8],
    offset: &Value,
    size: usize,
    signed: bool,
    little: bool,
) -> Result<Value, Thrown> {
    let offset = match offset {
        Value::Undefined => 0.0,
        Value::Number(n) => *n,
        other => {
            return Err(invalid_arg_type(
                "\"offset\" argument",
                "of type number",
                other,
            ));
        }
    };
    let last = bytes.len() as f64 - size as f64;
    if offset.floor() != offset || offset < 0.0 || offset > last {
        // `boundsError(offset, buf.length - size)`
        return Err(if offset.floor() != offset {
            Thrown::error(format!(
                "RangeError [ERR_OUT_OF_RANGE]: The value of \"offset\" is out of range. It must be an integer. Received {}",
                super::number::to_string(offset)
            ))
        } else if last < 0.0 {
            Thrown::error(
                "RangeError [ERR_BUFFER_OUT_OF_BOUNDS]: Attempt to access memory outside buffer bounds",
            )
        } else {
            Thrown::error(format!(
                "RangeError [ERR_OUT_OF_RANGE]: The value of \"offset\" is out of range. It must be >= 0 and <= {last}. Received {}",
                super::number::to_string(offset)
            ))
        });
    }
    let at = offset as usize;
    let mut chunk: Vec<u8> = bytes[at..at + size].to_vec();
    if little {
        chunk.reverse();
    }
    let unsigned = chunk.iter().fold(0u64, |n, &b| (n << 8) | u64::from(b));
    let value = if signed {
        let bits = size * 8;
        let sign = 1u64 << (bits - 1);
        if unsigned & sign != 0 {
            unsigned as f64 - (1u64 << bits) as f64
        } else {
            unsigned as f64
        }
    } else {
        unsigned as f64
    };
    Ok(Value::Number(value))
}

// --- crypto -------------------------------------------------------------------------

/// `createHash(algorithm, options)` and `createHmac(algorithm, key, options)`.
fn create_hash(args: &[Value], hmac: bool) -> Result<Value, Thrown> {
    let name = string_arg(&arg(args, 0), if hmac { "hmac" } else { "algorithm" })?;
    let options = arg(args, if hmac { 2 } else { 1 });
    if !options.is_nullish() {
        return Err(Thrown::unsupported(format!(
            "options of `{}()`",
            if hmac { "createHmac" } else { "createHash" }
        )));
    }
    let key = if hmac {
        let key = arg(args, 1);
        Some(match &key {
            Value::String(text) => text.to_utf8(),
            other => bytes_of(other).ok_or_else(|| {
                invalid_arg_type(
                    "\"key\" argument",
                    "of type string or an instance of ArrayBuffer, Buffer, TypedArray, DataView, KeyObject, or CryptoKey",
                    other,
                )
            })?,
        })
    } else {
        None
    };
    let algorithm = Algorithm::named(&name.to_string_lossy()).ok_or_else(|| {
        Thrown::unsupported(format!(
            "the digest `{name}` (nest-ultrafast has md5, sha1, sha224, sha256, sha384 and sha512)"
        ))
    })?;
    Ok(Value::from_object(Object::node_object(NodeObject::Hash(
        Box::new(HashState {
            algorithm,
            key,
            data: Vec::new(),
            finalized: false,
        }),
    ))))
}

fn hash_method(
    name: &str,
    object: &Arc<super::Shared<Object>>,
    args: &[Value],
) -> Result<Option<Value>, Thrown> {
    let finalized = || Thrown::error("Error [ERR_CRYPTO_HASH_FINALIZED]: Digest already called");
    match name {
        "update" => {
            let data = arg(args, 0);
            let encoding = arg(args, 1);
            if matches!(object.borrow().node(), Some(NodeObject::Hash(state)) if state.finalized) {
                return Err(finalized());
            }
            let bytes = match &data {
                Value::String(text) => {
                    // `validateEncoding(data, encoding)`
                    if let Value::String(name) = &encoding
                        && buffer::normalizes_to_hex(name)
                        && text.len() % 2 != 0
                    {
                        return Err(Thrown::error(format!(
                            "TypeError [ERR_INVALID_ARG_VALUE]: The argument 'encoding' is invalid for data of length {}. Received {}",
                            text.len(),
                            inspect::inspect(&encoding).to_string_lossy()
                        )));
                    }
                    let encoding = match &encoding {
                        Value::String(name) => buffer::parse_encoding(name, Some(Encoding::Utf8)),
                        _ => Some(Encoding::Utf8),
                    };
                    buffer::write(text, encoding.unwrap_or(Encoding::Utf8))
                }
                other => bytes_of(other).ok_or_else(|| {
                    invalid_arg_type(
                        "\"data\" argument",
                        "of type string or an instance of Buffer, TypedArray, or DataView",
                        other,
                    )
                })?,
            };
            if let Some(NodeObject::Hash(state)) = object.borrow().node_mut() {
                state.data.extend_from_slice(&bytes);
            }
            Ok(Some(Value::Object(Arc::clone(object))))
        }
        "digest" => {
            let encoding = arg(args, 0);
            let digest = {
                let mut guard = object.borrow();
                let Some(NodeObject::Hash(state)) = guard.node_mut() else {
                    unreachable!("a Hash");
                };
                if state.finalized {
                    if state.key.is_none() {
                        return Err(finalized());
                    }
                    None
                } else {
                    state.finalized = true;
                    Some(state.algorithm.digest(state.key.as_deref(), &state.data))
                }
            };
            let Some(digest) = digest else {
                // A second `hmac.digest(enc)`: `Buffer.from('')`, or its `toString(enc)`
                // (empty before the encoding is looked at).
                let buffer_named = matches!(&encoding, Value::String(s) if s.eq_str("buffer"));
                return Ok(Some(if encoding.truthy() && !buffer_named {
                    Value::str("")
                } else {
                    buffer(Vec::new())
                }));
            };
            // `this[kHandle].digest(outputEncoding && `${outputEncoding}`)`
            let encoding = if encoding.truthy() {
                buffer::parse_encoding(&encoding.to_js_string()?, None)
            } else {
                None
            };
            Ok(Some(match encoding {
                Some(encoding) => Value::String(buffer::slice(&digest, encoding)),
                None => buffer(digest),
            }))
        }
        _ => Ok(None),
    }
}

/// `randomBytes(size)`: random bytes from the operating system's source.
fn random_bytes(args: &[Value]) -> Result<Value, Thrown> {
    let size = number_in(&arg(args, 0), "size", 0.0, 2_147_483_647.0)?;
    if size > MAX_ALLOCATION {
        return Err(Thrown::unsupported(format!("randomBytes({size})")));
    }
    let mut bytes = vec![0u8; size as usize];
    super::crypto::fill_random(&mut bytes)?;
    Ok(buffer(bytes))
}

/// `timingSafeEqual(a, b)`
fn timing_safe_equal(args: &[Value]) -> Result<Value, Thrown> {
    let (a, b) = (arg(args, 0), arg(args, 1));
    let left = bytes_of(&a).ok_or_else(|| {
        invalid_arg_type(
            "\"buf1\" argument",
            "an instance of ArrayBuffer, Buffer, TypedArray, or DataView",
            &a,
        )
    })?;
    let right = bytes_of(&b).ok_or_else(|| {
        invalid_arg_type(
            "\"buf2\" argument",
            "an instance of ArrayBuffer, Buffer, TypedArray, or DataView",
            &b,
        )
    })?;
    if left.len() != right.len() {
        return Err(Thrown::error(
            "RangeError [ERR_CRYPTO_TIMING_SAFE_EQUAL_LENGTH]: Input buffers must have the same byte length",
        ));
    }
    Ok(Value::Bool(left == right))
}

// --- node:path ----------------------------------------------------------------------

fn path_function(name: &str, args: &[Value]) -> Result<Value, Thrown> {
    let text = |s: &str| Ok(Value::str(s));
    match name {
        "join" => {
            let mut parts = Vec::with_capacity(args.len());
            for value in args {
                parts.push(path_arg(value, "path")?);
            }
            let parts: Vec<&str> = parts.iter().map(String::as_str).collect();
            text(&path::join(&parts))
        }
        "resolve" => {
            let shortcut = args.is_empty()
                || (args.len() == 1
                    && matches!(&args[0], Value::String(s) if s.is_empty() || s.eq_str(".")));
            let cwd = cwd()?;
            if shortcut && cwd.starts_with('/') {
                return text(&cwd);
            }
            // From the last argument back to the first absolute one: Node validates only
            // the arguments it reads.
            let mut parts = Vec::new();
            for (i, value) in args.iter().enumerate().rev() {
                let part = path_arg(value, &format!("paths[{i}]"))?;
                let absolute = part.starts_with('/');
                parts.push(part);
                if absolute {
                    break;
                }
            }
            parts.reverse();
            let parts: Vec<&str> = parts.iter().map(String::as_str).collect();
            text(&path::resolve(&cwd, &parts))
        }
        "normalize" => text(&path::normalize(&path_arg(&arg(args, 0), "path")?)),
        "isAbsolute" => Ok(Value::Bool(
            path_arg(&arg(args, 0), "path")?.starts_with('/'),
        )),
        "dirname" => text(&path::dirname(&path_arg(&arg(args, 0), "path")?)),
        "extname" => text(path::extname(&path_arg(&arg(args, 0), "path")?)),
        "basename" => {
            let suffix = match arg(args, 1) {
                Value::Undefined => None,
                suffix => Some(path_arg(&suffix, "suffix")?),
            };
            let path = path_arg(&arg(args, 0), "path")?;
            text(&path::basename(&path, suffix.as_deref()))
        }
        "relative" => {
            let from = path_arg(&arg(args, 0), "from")?;
            let to = path_arg(&arg(args, 1), "to")?;
            text(&path::relative(&cwd()?, &from, &to))
        }
        _ => Err(Thrown::unsupported(format!("`path.{name}()`"))),
    }
}
