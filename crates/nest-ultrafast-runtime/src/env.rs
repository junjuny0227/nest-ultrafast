//! `process.env`: the environment as the application's code sees it.
//!
//! Node reads `process.env` from the process's environment and lets code change it:
//! `@nestjs/config` assigns the variables of a `.env` file to it while the application
//! loads, and everything that reads `process.env` afterwards (`app.listen(process.env.PORT
//! ?? 3000)`, a `useFactory`, a handler) sees them. This module is that one view: the
//! environment the binary started with, plus what was assigned since. Nothing here
//! changes the operating system's environment (Node's assignment does, but nothing the
//! binary runs reads it back), and the core names no package that assigns.

use std::{
    collections::HashMap,
    sync::{Mutex, MutexGuard, OnceLock, PoisonError},
};

use crate::js::{JsString, TypeError, Value};

fn variables() -> MutexGuard<'static, HashMap<String, String>> {
    static VARIABLES: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
    VARIABLES
        .get_or_init(|| {
            Mutex::new(
                std::env::vars_os()
                    .map(|(name, value)| {
                        (
                            name.to_string_lossy().into_owned(),
                            value.to_string_lossy().into_owned(),
                        )
                    })
                    .collect(),
            )
        })
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

/// `process.env[name]`, or `None` when it is not set.
pub fn var(name: &str) -> Option<String> {
    variables().get(name).cloned()
}

/// `name in process.env`
pub fn contains(name: &str) -> bool {
    variables().contains_key(name)
}

/// `process.env[name] = value`
pub fn set(name: &str, value: &str) {
    variables().insert(name.to_owned(), value.to_owned());
}

/// `process.env.NAME` in translated code: a string, or `undefined`.
pub fn read(name: &Value) -> Result<Value, TypeError> {
    let name = name.to_js_string()?.to_string_lossy();
    Ok(var(&name).map_or(Value::Undefined, |value| {
        Value::String(JsString::from(value.as_str()))
    }))
}
