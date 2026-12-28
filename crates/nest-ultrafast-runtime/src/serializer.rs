//! Nest's `ClassSerializerInterceptor` with class-transformer 0.5's `instanceToPlain`
//! (`classToPlain`), for the objects translated code can build.
//!
//! What `instanceToPlain` does with the default options (`exposeUnsetFields: true`, no
//! groups, versions, prefixes or `@Type`s, no circular check):
//!
//! - an array becomes a new array of its items, each transformed;
//! - an object becomes a new plain object. Its keys are its own enumerable keys, then
//!   the `@Expose()`d properties of its class, minus the `@Exclude()`d ones, without
//!   duplicates and without `__proto__` and `constructor`. Each value is read (a getter
//!   is called each time it is read: five times per key, as class-transformer reads
//!   `value[key]` five times), passed through the `@Transform()` functions of the
//!   property, and transformed in turn. `undefined` values are kept;
//! - anything else is returned as it is.
//!
//! class-transformer has no guard against cycles here, so a value that contains itself
//! overflows the stack: a `RangeError`, which Nest answers with a 500.

use crate::{
    exception::Thrown,
    js::{self, JsString, Object, Value, json::Ancestors, rx},
    pipeline::{self, Interceptor},
    stack,
};

/// `ClassSerializerInterceptor` with its default options (`new
/// ClassSerializerInterceptor(reflector)`, or the class itself in `@UseInterceptors()`
/// or `APP_INTERCEPTOR`):
///
/// ```js
/// async intercept(context, next) {
///   classTransformer = await pendingClassTransformer;
///   const options = { ...this.defaultOptions, ...contextOptions };
///   return next.handle().pipe(map((res) => this.serialize(res, options)));
/// }
/// ```
pub fn class_serializer_interceptor() -> Interceptor {
    pipeline::interceptor(|_context, next| {
        Ok(js::async_fn(async move {
            js::await_value(Value::Undefined).await?;
            rx::pipe(
                &next.handle(),
                "next.handle().pipe",
                vec![rx::map(|response, _| serialize(&response))],
            )
        }))
    })
}

/// `serialize(response, options)`: objects (arrays item by item) to plain values.
pub fn serialize(response: &Value) -> Result<Value, Thrown> {
    match response {
        Value::Array(items) => {
            let items: Vec<Value> = items.borrow().clone();
            let plain = items
                .iter()
                .map(transform_to_plain)
                .collect::<Result<Vec<_>, _>>()?;
            Ok(Value::array(plain))
        }
        Value::Object(_) => transform_to_plain(response),
        // Promises and Observables are objects too, and go through `instanceToPlain`,
        // which returns them as they are (it wraps a promise in another one, which
        // serializes the same way).
        other => Ok(other.clone()),
    }
}

/// `transformToPlain(plainOrClass, options)` without `options.type`.
fn transform_to_plain(value: &Value) -> Result<Value, Thrown> {
    if !value.truthy() {
        return Ok(value.clone());
    }
    instance_to_plain(value)
}

/// class-transformer's `instanceToPlain(value)`.
pub fn instance_to_plain(value: &Value) -> Result<Value, Thrown> {
    transform(value, &mut Ancestors::default())
}

/// `TransformOperationExecutor.transform` for `CLASS_TO_PLAIN`. `ancestors` are the
/// arrays and objects being transformed around this value: meeting one again is a
/// cycle, which class-transformer follows until V8's stack overflows.
fn transform(value: &Value, ancestors: &mut Ancestors) -> Result<Value, Thrown> {
    let address = value.address();
    if let Some(address) = address {
        if ancestors.len() >= stack::LEVELS || ancestors.contains(address) {
            return Err(stack::overflow());
        }
        stack::check()?;
        ancestors.push(address);
    }
    let result = stack::room(|| transform_value(value, ancestors));
    if address.is_some() {
        ancestors.pop();
    }
    result
}

fn transform_value(value: &Value, ancestors: &mut Ancestors) -> Result<Value, Thrown> {
    match value {
        Value::Array(items) => {
            let items: Vec<Value> = items.borrow().clone();
            let plain = items
                .iter()
                .map(|item| transform(item, ancestors))
                .collect::<Result<Vec<_>, _>>()?;
            Ok(Value::array(plain))
        }
        // `value instanceof Date`: `new Date(value.valueOf())`.
        Value::Object(_) if value.date_value().is_some() => {
            Ok(Value::date(value.date_value().unwrap_or(f64::NAN)))
        }
        Value::Object(_) if js::function::is_function(value) => Ok(value.clone()),
        Value::Object(object) if object.borrow().request().is_some() => Err(Thrown::unsupported(
            "the request object in a response that `ClassSerializerInterceptor` transforms"
                .to_owned(),
        )),
        // `value instanceof Buffer`: `Buffer.from(value)`.
        Value::Object(object) if object.borrow().node().is_some() => {
            match js::node::bytes_of(value) {
                Some(bytes) => Ok(js::node::buffer(bytes)),
                None => Err(Thrown::unsupported(
                    "a `URL`, `URLSearchParams`, `Hash`, Prisma `Decimal` or `Uint8Array` in a response that `ClassSerializerInterceptor` transforms".to_owned(),
                )),
            }
        }
        Value::Object(object)
            if {
                let object = object.borrow();
                object.collection().is_some() || object.cursor().is_some()
            } =>
        {
            // class-transformer turns a `Set` into an array and walks a `Map`'s keys as
            // properties: not reproduced.
            Err(Thrown::unsupported(
                "a `Map`, `Set` or iterator in a response that `ClassSerializerInterceptor` transforms".to_owned(),
            ))
        }
        Value::Object(object) => {
            // `targetType = value.constructor` when it is not `Object`: an own
            // `constructor` property that is truthy (no function can be one here) is taken
            // for a class, and reading its metadata (`target.prototype.constructor`)
            // throws.
            let constructor = object.borrow().get(&JsString::from("constructor")).cloned();
            if constructor.is_some_and(|value| value.truthy()) {
                return Err(js::TypeError(
                    "Cannot read properties of undefined (reading 'constructor')".to_owned(),
                )
                .into());
            }
            let (own, class) = {
                let object = object.borrow();
                let own: Vec<String> = object
                    .entries()
                    .map(|(key, _)| key.to_string_lossy())
                    .collect();
                (own, object.class())
            };
            // `getKeys`: own keys, then the exposed ones, minus the excluded ones.
            let mut keys = own;
            if let Some(class) = class {
                keys.extend(class.exposed.iter().map(|&k| k.to_owned()));
                keys.retain(|key| !class.excluded.contains(&key.as_str()));
            }
            let mut unique: Vec<String> = Vec::with_capacity(keys.len());
            for key in keys {
                if !unique.contains(&key) {
                    unique.push(key);
                }
            }
            let mut plain = Object::new();
            for key in unique {
                if key == "__proto__" || key == "constructor" {
                    continue;
                }
                // `value[valueKey] instanceof Function`, then `subValue = value[valueKey]`
                // (of a function what it returns).
                js::get(value, &key)?;
                let mut sub_value = js::get(value, &key)?;
                if js::function::is_function(&sub_value) {
                    if !sub_value.as_function().is_some_and(|f| f.is_constructed()) {
                        return Err(Thrown::unsupported(
                            "a function in a response that `ClassSerializerInterceptor` transforms"
                                .to_owned(),
                        ));
                    }
                    sub_value = Value::Undefined;
                }
                // `Array.isArray(value[valueKey])`
                js::get(value, &key)?;
                // `finalValue = value[transformKey]`, then the custom transformations.
                let mut final_value = js::get(value, &key)?;
                if let Some(class) = class {
                    for transform in class.transforms_of(&key) {
                        final_value = transform(final_value, Value::str(&key), value.clone())?;
                    }
                }
                // `value[transformKey] === finalValue ? subValue : finalValue`
                if js::get(value, &key)?.strict_equals(&final_value) {
                    final_value = sub_value;
                }
                let final_value = transform(&final_value, ancestors)?;
                plain.set(JsString::from(key.as_str()), final_value);
            }
            Ok(Value::from_object(plain))
        }
        other => Ok(other.clone()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::js::{Class, Transform, json};

    fn full_name(this: &Value) -> Result<Value, Thrown> {
        Ok(js::template(
            &["", " ", ""],
            &[js::get(this, "firstName")?, js::get(this, "lastName")?],
        )?)
    }

    fn role_name(value: Value, _key: Value, _obj: Value) -> Result<Value, Thrown> {
        js::get(&value, "name")
    }

    static USER: Class = Class {
        name: "UserEntity",
        getters: &[("fullName", &full_name)],
        exposed: &["fullName"],
        excluded: &["password"],
        transforms: &[("role", &[&role_name as Transform])],
    };

    fn json(value: &Value) -> String {
        json::stringify(value).unwrap().unwrap().to_string_lossy()
    }

    #[test]
    fn serializes_like_the_21_serializer_sample() {
        let user = Value::from_object(Object::instance_of_class(&USER));
        js::object_assign(
            &user,
            &[Value::object(vec![
                ("id", Value::Number(1.0)),
                ("firstName", Value::str("Kamil")),
                ("lastName", Value::str("Mysliwiec")),
                ("password", Value::str("password")),
                (
                    "role",
                    Value::object(vec![
                        ("id", Value::Number(1.0)),
                        ("name", Value::str("admin")),
                    ]),
                ),
            ])],
        )
        .unwrap();
        assert_eq!(
            json(&serialize(&user).unwrap()),
            r#"{"id":1,"firstName":"Kamil","lastName":"Mysliwiec","role":"admin","fullName":"Kamil Mysliwiec"}"#
        );
        // An array is serialized item by item; falsy items stay.
        let list = Value::array(vec![user.clone(), Value::Null, Value::Number(0.0)]);
        assert_eq!(
            json(&serialize(&list).unwrap()),
            r#"[{"id":1,"firstName":"Kamil","lastName":"Mysliwiec","role":"admin","fullName":"Kamil Mysliwiec"},null,0]"#
        );
        // Without the serializer, JSON has the own properties only.
        assert_eq!(
            json(&user),
            r#"{"id":1,"firstName":"Kamil","lastName":"Mysliwiec","password":"password","role":{"id":1,"name":"admin"}}"#
        );
    }

    #[test]
    fn plain_values_and_keys() {
        let plain = Value::object(vec![
            ("constructor", Value::Number(0.0)),
            ("a", Value::Undefined),
            (
                "b",
                Value::array(vec![Value::object(vec![("c", Value::Null)])]),
            ),
        ]);
        let out = serialize(&plain).unwrap();
        assert_eq!(json(&out), r#"{"b":[{"c":null}]}"#);
        // `undefined` is kept as a key (JSON drops it).
        let Value::Object(object) = &out else {
            panic!()
        };
        assert!(object.borrow().get(&JsString::from("a")).is_some());
        assert_eq!(json(&serialize(&Value::str("x")).unwrap()), r#""x""#);
        // A truthy own `constructor` is read as the class: class-transformer throws.
        let classy = Value::object(vec![("constructor", Value::str("x"))]);
        assert!(serialize(&classy).is_err());
    }

    #[test]
    fn a_cycle_is_a_range_error() {
        let a = Value::object(vec![]);
        js::set(&a, "self", a.clone()).unwrap();
        let error = serialize(&a).unwrap_err();
        assert!(
            matches!(&error, Thrown::Error(message) if message.text().contains("Maximum call stack size exceeded")),
            "{error:?}"
        );
    }
}
