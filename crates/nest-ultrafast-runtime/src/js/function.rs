//! Function values: an arrow function of the application that translated code passes
//! to a package's runtime support, which calls it later (Prisma's
//! `$transaction(async (tx) => ...)`).
//!
//! Each backend makes one from its own code (the engine's VM from a closure of the
//! bytecode, native code from a Rust closure), so package code calls both alike: with
//! the arguments, getting the value the function returns (for an `async` one, the
//! promise it returns at once) or what it throws.
//!
//! The frontend allows an arrow function only where a package takes it, so translated code
//! holds one as a value of its own in two cases: the acknowledgement of a Socket.IO
//! message, and the `new Function()` that `ValidationPipe` makes for a DTO imported with
//! `import type`. What each shows of itself is its [`Look`]: `typeof`, `name`, `length`,
//! its own properties, JSON (nothing) and `util.inspect` are Node's, the rest is refused.

use std::{
    fmt,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use super::{JsString, Object, TypeError, Value};
use crate::{Outcome, Thrown};

type Callable = dyn Fn(Vec<Value>) -> Result<Value, Thrown> + Send + Sync;

/// A JavaScript function made from code of the application.
#[derive(Clone)]
pub struct Function(Arc<Callable>, Look);

/// What a function looks like as a value.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Look {
    /// Not known: translated code never holds it.
    Hidden,
    /// `return function (...args) { ... }` of a library.
    Anonymous,
    /// `new Function()`
    Constructed,
}

/// Whether the process made a function that shows itself.
static SHOWN: AtomicBool = AtomicBool::new(false);

/// The properties a function has from its prototypes or, not enumerable, of its own.
const INHERITED: &[&str] = &[
    "apply",
    "arguments",
    "bind",
    "call",
    "caller",
    "constructor",
    "hasOwnProperty",
    "isPrototypeOf",
    "propertyIsEnumerable",
    "prototype",
    "toLocaleString",
    "toString",
    "valueOf",
    "__defineGetter__",
    "__defineSetter__",
    "__lookupGetter__",
    "__lookupSetter__",
    "__proto__",
];

impl fmt::Debug for Function {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[Function (anonymous)]")
    }
}

impl Function {
    pub fn new(
        call: impl Fn(Vec<Value>) -> Result<Value, Thrown> + Send + Sync + 'static,
    ) -> Function {
        Function(Arc::new(call), Look::Hidden)
    }

    /// The same, for a function that a library writes as `function (...args) { ... }`.
    pub fn anonymous(
        call: impl Fn(Vec<Value>) -> Result<Value, Thrown> + Send + Sync + 'static,
    ) -> Function {
        SHOWN.store(true, Ordering::Relaxed);
        Function(Arc::new(call), Look::Anonymous)
    }

    /// `new Function()`: it does nothing.
    pub fn constructed() -> Function {
        SHOWN.store(true, Ordering::Relaxed);
        Function(Arc::new(|_| Ok(Value::Undefined)), Look::Constructed)
    }

    /// Whether translated code of this process may hold a function as a value.
    pub fn any_shown() -> bool {
        SHOWN.load(Ordering::Relaxed)
    }

    /// Whether it is a [`Function::constructed`].
    pub fn is_constructed(&self) -> bool {
        self.1 == Look::Constructed
    }

    /// `util.inspect(function)` without own properties, when it is known.
    pub fn text(&self) -> Option<&'static str> {
        match self.1 {
            Look::Hidden => None,
            Look::Anonymous => Some("[Function (anonymous)]"),
            Look::Constructed => Some("[Function: anonymous]"),
        }
    }

    /// `String(function)`, V8's source text.
    pub fn source(&self) -> Result<JsString, Thrown> {
        match self.1 {
            Look::Constructed => Ok(JsString::from("function anonymous(\n) {\n\n}")),
            _ => Err(Thrown::unsupported(
                "a function converted to a string (V8 gives its source text)".to_owned(),
            )),
        }
    }

    /// `function[key]` where `key` is none of its enumerable properties.
    pub fn property(&self, key: &JsString) -> Outcome {
        let known = self.1 != Look::Hidden;
        match key.to_string_lossy().as_str() {
            "name" if known => Ok(Value::str(match self.1 {
                Look::Constructed => "anonymous",
                _ => "",
            })),
            "length" if known => Ok(Value::Number(0.0)),
            name if name == "name" || name == "length" || INHERITED.contains(&name) => Err(
                Thrown::unsupported(format!("reading `{name}` of a function")),
            ),
            _ => Ok(Value::Undefined),
        }
    }

    /// Refuses `function[key] = ...`, or throws as V8, for what is no property of the
    /// application's.
    pub fn writable(&self, key: &JsString) -> Result<(), Thrown> {
        let name = key.to_string_lossy();
        if ["name", "length"].contains(&name.as_str()) {
            return Err(TypeError(format!(
                "Cannot assign to read only property '{name}' of function '{}'",
                self.source()?
            ))
            .into());
        }
        if INHERITED.contains(&name.as_str()) {
            return Err(Thrown::unsupported(format!(
                "setting `{name}` of a function"
            )));
        }
        Ok(())
    }

    /// Calls it with `args` (`this` is `undefined`: an arrow function has its own).
    pub fn call(&self, args: Vec<Value>) -> Outcome {
        crate::stack::room(|| {
            crate::stack::check()?;
            (self.0)(args)
        })
    }
}

/// Whether `typeof value` is `"function"`: a function, or a class as a value.
pub fn is_function(value: &Value) -> bool {
    match value {
        Value::Object(object) => {
            let object = object.borrow();
            object.function().is_some()
                || matches!(object.node(), Some(super::node::NodeObject::Class(_)))
        }
        _ => false,
    }
}

impl Value {
    /// The function object of `function`.
    pub fn function(function: Function) -> Value {
        Value::from_object(Object::of_function(function))
    }

    /// The function this value is, if it is one.
    pub fn as_function(&self) -> Option<Function> {
        match self {
            Value::Object(object) => object.borrow().function().cloned(),
            _ => None,
        }
    }
}
