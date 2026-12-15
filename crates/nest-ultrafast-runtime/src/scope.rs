//! The module scope of the application (M10): its module-level values (`const`s,
//! `enum` objects, static fields) that the code reads. Node evaluates a file's top-level
//! code once, while the file loads, in import order; both backends evaluate these
//! values once at startup, in that order, before any other code of the application,
//! and keep them here: the engine in its VM, the native backend in a `static`.

use std::sync::{Mutex, MutexGuard, PoisonError};

use crate::{Thrown, Value};

/// The module-level values, by index (the program's order).
#[derive(Debug, Default)]
pub struct Scope(Mutex<Vec<Value>>);

impl Scope {
    pub const fn new() -> Scope {
        Scope(Mutex::new(Vec::new()))
    }

    /// Sets the next value: they are evaluated one after the other, and each may read
    /// the ones before it.
    pub fn define(&self, value: Value) {
        self.lock().push(value);
    }

    /// The value at `index`.
    pub fn load(&self, index: u32) -> Result<Value, Thrown> {
        self.lock()
            .get(index as usize)
            .cloned()
            .ok_or_else(|| unset(index))
    }

    /// Assigns the value at `index` (a static field).
    pub fn store(&self, index: u32, value: Value) -> Result<(), Thrown> {
        let mut values = self.lock();
        let slot = values.get_mut(index as usize).ok_or_else(|| unset(index))?;
        *slot = value;
        Ok(())
    }

    fn lock(&self) -> MutexGuard<'_, Vec<Value>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The frontend lets code read a value only after it is evaluated: this is a bug.
fn unset(index: u32) -> Thrown {
    Thrown::error(format!(
        "Error: module-level value {index} used before it was evaluated"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_are_defined_in_order_and_assigned_in_place() {
        let scope = Scope::new();
        assert!(scope.load(0).is_err());
        scope.define(Value::Number(1.0));
        scope.define(Value::str("a"));
        scope.store(0, Value::Number(2.0)).unwrap();
        assert!(matches!(scope.load(0), Ok(Value::Number(n)) if n == 2.0));
        assert!(scope.store(2, Value::Null).is_err());
    }
}
