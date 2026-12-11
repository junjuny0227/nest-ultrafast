//! The request as a route handler's parameter decorators see it.

use std::{cell::OnceCell, sync::Arc};

use crate::{
    express::{HeaderValue, RequestHead},
    js::{JsString, Object, Value},
    querystring,
};

/// What `@Param()`, `@Query()`, `@Body()` and `@Headers()` read from.
pub struct Request<'a> {
    head: &'a RequestHead,
    params: Vec<(String, JsString)>,
    body: Value,
    params_object: OnceCell<Value>,
    headers_object: OnceCell<Value>,
}

impl<'a> Request<'a> {
    pub fn new(head: &'a RequestHead, params: Vec<(String, JsString)>, body: Value) -> Self {
        Request {
            head,
            params,
            body,
            params_object: OnceCell::new(),
            headers_object: OnceCell::new(),
        }
    }

    /// `@Param()`: `req.params`, an object without a prototype, the same one each time.
    pub fn params(&self) -> Value {
        self.params_object
            .get_or_init(|| {
                let mut object = Object::with_null_prototype();
                for (name, value) in &self.params {
                    object.set(JsString::from(name.as_str()), Value::String(value.clone()));
                }
                Value::from_object(object)
            })
            .clone()
    }

    /// `@Param(name)`: `req.params[name]`.
    pub fn param(&self, name: &str) -> Value {
        self.params
            .iter()
            .find(|(n, _)| n == name)
            .map_or(Value::Undefined, |(_, v)| Value::String(v.clone()))
    }

    /// `@Query()`: `req.query`, an Express getter that parses the query string again on
    /// every read, so each read is a new object.
    pub fn query(&self) -> Value {
        let qs = self
            .head
            .query_string()
            .map(JsString::from)
            .unwrap_or_default();
        Value::from_object(querystring::parse(&qs))
    }

    /// `@Query(name)`: `req.query[name]`.
    pub fn query_value(&self, name: &str) -> Value {
        self.query()
            .get(&JsString::from(name))
            .unwrap_or(Value::Undefined)
    }

    /// `@Body()`: `req.body`.
    pub fn body(&self) -> Value {
        self.body.clone()
    }

    /// `@Body(name)`: Nest's `getBodyProperty`. Plain objects are indexed; anything
    /// else only by its own properties (an array's indices and `length`).
    pub fn body_value(&self, name: &str) -> Value {
        let key = JsString::from(name);
        match &self.body {
            Value::Undefined | Value::Null => self.body.clone(),
            Value::Object(_) => self.body.get(&key).unwrap_or(Value::Undefined),
            other if other.has_own(&key) => other.get(&key).unwrap_or(Value::Undefined),
            _ => Value::Undefined,
        }
    }

    /// `@Headers()`: `req.headers`, the same object each time.
    pub fn headers(&self) -> Value {
        self.headers_object
            .get_or_init(|| {
                let mut object = Object::new();
                for (name, value) in self.head.header_entries() {
                    let value = match value {
                        HeaderValue::One(value) => Value::String(value),
                        HeaderValue::Many(values) => {
                            Value::Array(Arc::new(values.into_iter().map(Value::String).collect()))
                        }
                    };
                    object.set(JsString::from(name.as_str()), value);
                }
                Value::from_object(object)
            })
            .clone()
    }

    /// `@Headers(name)`: `req.headers[name.toLowerCase()]` (the translator passes the
    /// name already lower-cased).
    pub fn header(&self, lower_case_name: &str) -> Value {
        self.headers()
            .get(&JsString::from(lower_case_name))
            .unwrap_or(Value::Undefined)
    }
}
