//! Classes of the application whose instances are JavaScript objects: the entities a
//! handler creates with `new` (`new UserEntity({ ... })`), with their getters and the
//! class-transformer metadata of their decorators (`@Exclude`, `@Expose`,
//! `@Transform`), which `ClassSerializerInterceptor` reads ([`crate::serializer`]).

use std::fmt;

use super::Value;
use crate::exception::Thrown;

/// A getter on the class's prototype (`get fullName() { ... }`), called with the
/// instance as `this`.
pub type Getter = fn(&Value) -> Result<Value, Thrown>;

/// A `@Transform(({ value, key, obj, type }) => ...)` function: `value`, `key` and
/// `obj` (the instance).
pub type Transform = fn(Value, Value, Value) -> Result<Value, Thrown>;

/// A class of the application, generated as a `static`.
pub struct Class {
    pub name: &'static str,
    /// Getters, by property name.
    pub getters: &'static [(&'static str, Getter)],
    /// `@Expose()`d properties that apply when serializing (`instanceToPlain`), in the
    /// order class-transformer stores them (the order of the decorated members).
    pub exposed: &'static [&'static str],
    /// `@Exclude()`d properties that apply when serializing.
    pub excluded: &'static [&'static str],
    /// `@Transform()` functions that apply when serializing, by property, each list in
    /// the order class-transformer applies them (top decorator first).
    pub transforms: &'static [(&'static str, &'static [Transform])],
}

impl Class {
    pub fn getter(&self, key: &str) -> Option<Getter> {
        self.getters
            .iter()
            .find(|(name, _)| *name == key)
            .map(|(_, getter)| *getter)
    }

    pub fn transforms_of(&self, key: &str) -> &'static [Transform] {
        self.transforms
            .iter()
            .find(|(name, _)| *name == key)
            .map_or(&[], |(_, list)| *list)
    }
}

impl fmt::Debug for Class {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "class {}", self.name)
    }
}
