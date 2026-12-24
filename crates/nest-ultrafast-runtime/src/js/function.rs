//! Function values: an arrow function of the application that translated code passes
//! to a package's runtime support, which calls it later (Prisma's
//! `$transaction(async (tx) => ...)`).
//!
//! Each backend makes one from its own code (the engine's VM from a closure of the
//! bytecode, native code from a Rust closure), so package code calls both alike: with
//! the arguments, getting the value the function returns (for an `async` one, the
//! promise it returns at once) or what it throws.
//!
//! Translated code never holds one as a value of its own: the frontend allows an arrow
//! function only where a package takes it, so nothing reads its properties, prints it
//! or serializes it. `typeof` still says `"function"`.

use std::{fmt, sync::Arc};

use super::{Object, Value};
use crate::{Outcome, Thrown};

type Callable = dyn Fn(Vec<Value>) -> Result<Value, Thrown> + Send + Sync;

/// A JavaScript function made from code of the application.
#[derive(Clone)]
pub struct Function(Arc<Callable>);

impl fmt::Debug for Function {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[Function (anonymous)]")
    }
}

impl Function {
    pub fn new(
        call: impl Fn(Vec<Value>) -> Result<Value, Thrown> + Send + Sync + 'static,
    ) -> Function {
        Function(Arc::new(call))
    }

    /// Calls it with `args` (`this` is `undefined`: an arrow function has its own).
    pub fn call(&self, args: Vec<Value>) -> Outcome {
        crate::stack::room(|| {
            crate::stack::check()?;
            (self.0)(args)
        })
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
