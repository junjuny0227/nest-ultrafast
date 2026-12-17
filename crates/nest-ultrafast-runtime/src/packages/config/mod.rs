//! `@nestjs/config` 12.1.1: `ConfigModule.forRoot()`'s env files, the configuration
//! that `load` factories and `ConfigModule.forFeature()` register, and
//! `ConfigService`'s `get` and `getOrThrow`.
//!
//! **Env files** ([`load_env`]). `forRoot()` reads its env files while the module that
//! calls it loads, before `NestFactory.create()`: `envFilePath` (one path or a list,
//! relative to the working directory), else `.env` of the working directory. A file
//! that does not exist is skipped; each is parsed by dotenv 18.0.3 ([`dotenv`]); a
//! variable defined in two files gets the first file's value, one with a NUL character
//! stops the application. Each variable is then assigned to `process.env`
//! ([`crate::env`]) unless `process.env` already has it, so the environment the process
//! started with wins over the files (`override: true` turns that around). Everything that
//! reads `process.env` afterwards sees them: the `load` factories, `app.listen()`, the
//! application's code.
//!
//! **The configuration** is one object for the whole process (the package's
//! `CONFIGURATION_TOKEN`, provided by a global module): each `ConfigService` provider
//! merges the values of its module's configuration factories into it when it is created
//! ([`service`]), a `registerAs('name', ...)` factory's under its name (`setProperty`), a
//! plain factory's into the root (`Object.assign`).
//!
//! **`get(path, defaultValue)`** (every `ConfigService` is the same instance, so all of
//! them answer the same): the configuration at `path`, a property path (`database.host`,
//! `list[0]`, or a key that exists as it is), if it is not `undefined`; else
//! `process.env` at the same path (unless `skipProcessEnv`); else the default. A path
//! only reaches own properties (and an entity's getters), never a member of a built-in
//! prototype (`constructor`, `toString`, `__proto__`): those are `undefined`.
//! `getOrThrow` throws `TypeError: Configuration key "<path>" does not exist` instead of
//! answering `undefined`. `cache: true` changes nothing observable here: it caches what
//! `process.env` held, which nothing changes after startup.

pub mod dotenv;

use std::sync::{
    Arc, OnceLock,
    atomic::{AtomicBool, Ordering},
};

use crate::{
    Outcome,
    di::{self, Factory, Injected, Instance},
    env,
    exception::Thrown,
    js::{self, JsString, TypeError, Value},
    packages::FsPath,
};

/// An env file of `envFilePath`, and how the application wrote it (for messages).
#[derive(Clone, Debug)]
pub struct EnvFile {
    pub path: FsPath,
    pub shown: String,
}

/// What `ConfigModule.forRoot(options)` does before the application starts.
#[derive(Clone, Debug, Default)]
pub struct Root {
    /// `envFilePath`; `None`: `.env` of the working directory.
    pub env_files: Option<Vec<EnvFile>>,
    pub ignore_env_file: bool,
    /// `override`: the files' values replace the environment's.
    pub override_env: bool,
    pub skip_process_env: bool,
}

/// `skipProcessEnv` of `forRoot()`: `get` does not look at `process.env`.
static SKIP_PROCESS_ENV: AtomicBool = AtomicBool::new(false);

/// `forRoot()`'s `loadEnv(options)`: reads the env files and assigns their variables to
/// `process.env`. An error is what ends the process before it starts.
pub fn load_env(root: &Root) -> Result<(), String> {
    SKIP_PROCESS_ENV.store(root.skip_process_env, Ordering::Relaxed);
    if root.ignore_env_file {
        return Ok(());
    }
    let files = match &root.env_files {
        Some(files) => files.clone(),
        None => {
            let path = FsPath::cwd(".env");
            vec![EnvFile {
                shown: path.resolve(),
                path,
            }]
        }
    };
    let mut config: Vec<(String, String)> = Vec::new();
    for file in &files {
        let path = file.path.resolve();
        // `fs.existsSync(path)`
        if std::fs::metadata(&path).is_err() {
            continue;
        }
        let bytes = std::fs::read(&path)
            .map_err(|error| format!("reading the env file {}: {error}", file.shown))?;
        for (key, value) in dotenv::parse(&bytes) {
            if key == "__proto__" || config.iter().any(|(k, _)| *k == key) {
                continue;
            }
            if value.contains('\0') {
                return Err(format!(
                    "Environment variable \"{key}\" in \"{}\" contains a NUL character",
                    file.shown
                ));
            }
            config.push((key, value));
        }
    }
    for (key, value) in config {
        if root.override_env || !env::contains(&key) {
            env::set(&key, &value);
        }
    }
    Ok(())
}

/// The configuration object (`CONFIGURATION_TOKEN`).
fn host() -> &'static Value {
    static HOST: OnceLock<Value> = OnceLock::new();
    HOST.get_or_init(|| Value::from_object(js::Object::new()))
}

/// The `ConfigService` of one `ConfigModule.forRoot()` or `forFeature()`: its
/// dependencies are the values of the module's configuration factories, in order, and
/// `namespaces[i]` is the name `registerAs()` gave factory `i` (`None` for a plain
/// factory).
pub fn service(namespaces: Vec<Option<String>>) -> Factory {
    Factory::new(move |deps: &[Injected]| {
        for (index, namespace) in namespaces.iter().enumerate() {
            merge(di::value(deps, index), namespace.as_deref())?;
        }
        Ok(Arc::new(ConfigService) as Instance)
    })
    .dispatch(ConfigService::dispatch)
}

/// `mergeConfigObject(host, partial, token)`
fn merge(partial: Value, namespace: Option<&str>) -> Result<(), Thrown> {
    match namespace {
        Some(token) if !token.is_empty() => set_property(host(), &Value::str(token), partial),
        _ => js::object_assign(host(), &[partial]).map(|_| ()),
    }
}

/// `ConfigService`: all of its state is the process's.
pub struct ConfigService;

impl ConfigService {
    /// Calls by name from translated code.
    pub fn dispatch(_: &Instance, method: &str, args: Vec<Value>) -> Option<Outcome> {
        match method {
            "get" => Some(get(&args)),
            "getOrThrow" => Some(get_or_throw(&args)),
            _ => None,
        }
    }
}

/// `get(propertyPath, defaultValueOrOptions, options)`
pub fn get(args: &[Value]) -> Outcome {
    get_with(args, SKIP_PROCESS_ENV.load(Ordering::Relaxed))
}

/// The package's `get` and `getOrThrow` on the instance of an application class that
/// extends `ConfigService` (`config.get`, `config.found`): the same configuration, no
/// cache, and `process.env` read whatever `skipProcessEnv` says (it is set on the
/// package's own instance only).
pub fn call(function: &str, args: Vec<Value>) -> Outcome {
    match function {
        "get" => get_with(&args, false),
        // `if (isUndefined(value)) throw new TypeError(...)` of `getOrThrow`, after its
        // `this.get(...)`: the value, then the path.
        "found" => {
            let value = di::arg(&args, 0);
            if matches!(value, Value::Undefined) {
                return Err(missing(&di::arg(&args, 1))?);
            }
            Ok(value)
        }
        other => Err(Thrown::unsupported(format!(
            "the package function `config.{other}`"
        ))),
    }
}

fn get_with(args: &[Value], skip_process_env: bool) -> Outcome {
    let path = di::arg(args, 0);
    let internal = resolve(&Base::Value(host().clone()), &path)?;
    if !matches!(internal, Value::Undefined) {
        return Ok(internal);
    }
    let default_or_options = di::arg(args, 1);
    let default = if is_get_options(&default_or_options)? && !di::arg(args, 2).truthy() {
        Value::Undefined
    } else {
        default_or_options
    };
    if !skip_process_env {
        let value = resolve(&Base::Env, &path)?;
        if !matches!(value, Value::Undefined) {
            return Ok(value);
        }
    }
    Ok(default)
}

/// `getOrThrow(propertyPath, defaultValueOrOptions, options)`
pub fn get_or_throw(args: &[Value]) -> Outcome {
    let value = get(args)?;
    if matches!(value, Value::Undefined) {
        return Err(missing(&di::arg(args, 0))?);
    }
    Ok(value)
}

/// `new TypeError(`Configuration key "${propertyPath.toString()}" does not exist`)`:
/// exact for a string key.
fn missing(key: &Value) -> Result<Thrown, Thrown> {
    let thrown: Thrown = TypeError(format!(
        "Configuration key \"{}\" does not exist",
        key.to_js_string()?
    ))
    .into();
    Ok(if matches!(key, Value::String(_)) {
        thrown.exactly()
    } else {
        thrown
    })
}

/// `options && options?.infer && Object.keys(options).length === 1`
fn is_get_options(value: &Value) -> Result<bool, Thrown> {
    let Value::Object(object) = value else {
        return Ok(false);
    };
    let one_key = object.borrow().len() == 1;
    Ok(one_key && js::get(value, "infer")?.truthy())
}

/// What a property path starts from.
enum Base {
    /// `process.env`: its variables are its own properties.
    Env,
    Value(Value),
}

/// Keys a path never goes through.
const UNSAFE_KEYS: [&str; 3] = ["__proto__", "constructor", "prototype"];

/// `isReachable(target, key)`: an own property, or a getter of an entity class (the
/// prototypes of plain objects, arrays, strings and numbers are built-ins).
fn reachable(target: &Value, key: &JsString) -> bool {
    if target.has_own(key) {
        return true;
    }
    if UNSAFE_KEYS.iter().any(|unsafe_key| key.eq_str(unsafe_key)) {
        return false;
    }
    match target {
        Value::Object(object) => object
            .borrow()
            .class()
            .is_some_and(|class| class.getter(&key.to_string_lossy()).is_some()),
        _ => false,
    }
}

/// `toSegments(Object(object), path)`: the path as it is when the root has it as a key
/// (or it is no string), else es-toolkit's `toPath` when that gives more than one.
fn segments(root: &Base, path: &Value) -> Result<Vec<JsString>, TypeError> {
    let key = path.to_js_string()?;
    let as_is = match (root, path) {
        (_, value) if !matches!(value, Value::String(_)) => true,
        (Base::Env, _) => env::contains(&key.to_string_lossy()),
        (Base::Value(value), _) => reachable(value, &key),
    };
    if as_is {
        return Ok(vec![key]);
    }
    let split = to_path(key.units());
    Ok(if split.len() > 1 { split } else { vec![key] })
}

/// `resolveProperty(object, path).value`
fn resolve(root: &Base, path: &Value) -> Result<Value, Thrown> {
    let mut current: Option<Value> = None;
    for key in segments(root, path)? {
        let next = match &current {
            None => match root {
                Base::Env => env::var(&key.to_string_lossy()).map(|v| Value::str(&v)),
                Base::Value(value) => step(value, &key)?,
            },
            Some(Value::Undefined | Value::Null) => None,
            Some(value) => step(value, &key)?,
        };
        match next {
            Some(value) => current = Some(value),
            None => return Ok(Value::Undefined),
        }
    }
    Ok(current.unwrap_or(Value::Undefined))
}

/// `target[key]` if `key` is reachable.
fn step(target: &Value, key: &JsString) -> Result<Option<Value>, Thrown> {
    if !reachable(target, key) {
        return Ok(None);
    }
    Ok(Some(match target {
        Value::Object(_) => js::get(target, &key.to_string_lossy())?,
        other => other.get(key)?,
    }))
}

/// `setProperty(object, path, value)`: creates the objects (or arrays, before an index)
/// on the way; a path through `__proto__`, `constructor` or `prototype` does nothing.
fn set_property(object: &Value, path: &Value, value: Value) -> Result<(), Thrown> {
    let segments = segments(&Base::Value(object.clone()), path)?;
    if segments
        .iter()
        .any(|key| UNSAFE_KEYS.iter().any(|unsafe_key| key.eq_str(unsafe_key)))
    {
        return Ok(());
    }
    let mut current = object.clone();
    for (i, key) in segments.iter().enumerate() {
        let name = key.to_string_lossy();
        if i + 1 == segments.len() {
            js::set(&current, &name, value)?;
            break;
        }
        let existing = if current.has_own(key) {
            js::get(&current, &name)?
        } else {
            Value::Undefined
        };
        let next = if matches!(existing, Value::Array(_) | Value::Object(_)) {
            existing
        } else {
            let fresh = if is_index(&segments[i + 1]) {
                Value::array(Vec::new())
            } else {
                Value::from_object(js::Object::new())
            };
            js::set(&current, &name, fresh.clone())?;
            fresh
        };
        current = next;
    }
    Ok(())
}

/// `/^(?:0|[1-9]\d*)$/`
fn is_index(key: &JsString) -> bool {
    let units = key.units();
    let digit = |u: u16| (0x30..=0x39).contains(&u);
    !units.is_empty() && units.iter().all(|&u| digit(u)) && (units.len() == 1 || units[0] != 0x30)
}

/// es-toolkit 1.53.1's `toPath(deepKey)` for a string: `a.b`, `a[0]`, `a["b.c"]`.
pub fn to_path(key: &[u16]) -> Vec<JsString> {
    let mut result: Vec<Vec<u16>> = Vec::new();
    if key.is_empty() {
        return Vec::new();
    }
    let (dot, open, close, backslash) = (0x2e, 0x5b, 0x5d, 0x5c);
    let (double, single) = (0x22, 0x27);
    let mut current: Vec<u16> = Vec::new();
    let mut quote: Option<u16> = None;
    let mut bracket = false;
    let mut bracket_had_quote = false;
    if key[0] == dot {
        result.push(Vec::new());
    }
    let mut index = 0;
    while index < key.len() {
        let c = key[index];
        if let Some(q) = quote {
            if c == backslash && index + 1 < key.len() {
                index += 1;
                current.push(key[index]);
            } else if c == q {
                quote = None;
            } else {
                current.push(c);
            }
        } else if bracket {
            if c == double || c == single {
                quote = Some(c);
                bracket_had_quote = true;
            } else if c == close {
                bracket = false;
                if !bracket_had_quote && current.contains(&dot) && !is_bracket_number(&current) {
                    for segment in current.split(|&u| u == dot) {
                        if !segment.is_empty() {
                            result.push(segment.to_vec());
                        }
                    }
                } else {
                    result.push(std::mem::take(&mut current));
                }
                current.clear();
            } else {
                current.push(c);
            }
        } else if c == open {
            bracket = true;
            bracket_had_quote = false;
            if !current.is_empty() {
                result.push(std::mem::take(&mut current));
            }
        } else if c == dot {
            if !current.is_empty() {
                result.push(std::mem::take(&mut current));
            }
            match key.get(index + 1) {
                None => result.push(Vec::new()),
                Some(&next) if next == dot => result.push(Vec::new()),
                Some(_) => {}
            }
        } else {
            current.push(c);
        }
        index += 1;
    }
    if !current.is_empty() {
        result.push(current);
    }
    result.into_iter().map(JsString::from_units).collect()
}

/// `/^-?\d+(?:\.\d+)?$/`
fn is_bracket_number(key: &[u16]) -> bool {
    let digit = |u: &u16| (0x30..=0x39).contains(u);
    let rest = key.strip_prefix(&[0x2d]).unwrap_or(key);
    let (whole, fraction) = match rest.iter().position(|&u| u == 0x2e) {
        Some(at) => (&rest[..at], Some(&rest[at + 1..])),
        None => (rest, None),
    };
    !whole.is_empty()
        && whole.iter().all(digit)
        && fraction.is_none_or(|f| !f.is_empty() && f.iter().all(digit))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path(text: &str) -> Vec<String> {
        to_path(&text.encode_utf16().collect::<Vec<_>>())
            .iter()
            .map(|s| s.to_string_lossy())
            .collect()
    }

    #[test]
    fn to_path_is_es_toolkits() {
        assert_eq!(path("a.b.c"), ["a", "b", "c"]);
        assert_eq!(path("a[b][c]"), ["a", "b", "c"]);
        assert_eq!(path(".a.b"), ["", "a", "b"]);
        assert_eq!(path("a[\"b.c\"].d"), ["a", "b.c", "d"]);
        assert_eq!(path("a[b.c]"), ["a", "b", "c"]);
        assert_eq!(path("a[1.5]"), ["a", "1.5"]);
        assert_eq!(path("a."), ["a", ""]);
        assert_eq!(path("a..b"), ["a", "", "b"]);
        assert!(path("").is_empty());
    }

    #[test]
    fn paths_reach_own_properties_only() {
        let config = Value::object(vec![
            ("db", Value::object(vec![("host", Value::str("h"))])),
            ("a.b", Value::str("dotted")),
            ("list", Value::array(vec![Value::str("x")])),
        ]);
        let root = Base::Value(config);
        let get = |p: &str| resolve(&root, &Value::str(p)).unwrap();
        assert!(get("db.host").strict_equals(&Value::str("h")));
        assert!(get("a.b").strict_equals(&Value::str("dotted")));
        assert!(get("list[0]").strict_equals(&Value::str("x")));
        assert!(get("list.length").strict_equals(&Value::Number(1.0)));
        assert!(matches!(get("db.host.length"), Value::Number(n) if n == 1.0));
        for missing in [
            "constructor",
            "toString",
            "__proto__",
            "db.missing.x",
            "list.1",
        ] {
            assert!(matches!(get(missing), Value::Undefined), "{missing}");
        }
    }

    #[test]
    fn set_property_nests_and_ignores_unsafe_paths() {
        let object = Value::from_object(js::Object::new());
        set_property(&object, &Value::str("a.b"), Value::Number(1.0)).unwrap();
        set_property(&object, &Value::str("l[0]"), Value::Number(2.0)).unwrap();
        set_property(&object, &Value::str("__proto__.x"), Value::Number(3.0)).unwrap();
        assert_eq!(
            js::json_stringify(&object)
                .unwrap()
                .to_js_string()
                .unwrap()
                .to_string_lossy(),
            "{\"a\":{\"b\":1},\"l\":[2]}"
        );
    }
}
