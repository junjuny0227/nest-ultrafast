//! What a handler (or the request pipeline before it) throws, and how Nest's built-in
//! exception filter answers it.

use crate::js::{JsString, Object, TypeError, Value, json};

/// A thrown value, already reduced to what the reply needs.
#[derive(Clone, Debug)]
pub enum Thrown {
    /// An `HttpException` (or subclass): `body` is what `BaseExceptionFilter` passes to
    /// `reply(response, body, status)`.
    Http { status: u16, body: Value },
    /// Any other error, a `TypeError` for example. Nest answers
    /// `{"statusCode":500,"message":"Internal server error"}` and logs it.
    Error(String),
    /// Request input that nest-ultrafast cannot handle the way Node would. It answers a
    /// 500 and logs why, instead of answering something different from Nest.
    Unsupported(String),
}

impl From<TypeError> for Thrown {
    fn from(error: TypeError) -> Self {
        Thrown::Error(error.to_string())
    }
}

impl Thrown {
    /// `new HttpException(response, status, options)`
    pub fn http_exception(response: Value, status: u16, options: Option<&Value>) -> Thrown {
        let body = if response.is_object() {
            response
        } else {
            let mut body = Object::new();
            body.set(
                JsString::from("statusCode"),
                Value::Number(f64::from(status)),
            );
            body.set(JsString::from("message"), response);
            if let Some(code) = options.and_then(error_code) {
                body.set(JsString::from("errorCode"), code);
            }
            Value::from_object(body)
        };
        Thrown::Http { status, body }
    }

    /// `new BadRequestException(objectOrError, descriptionOrOptions)` and the other
    /// built-in subclasses, which share one constructor shape:
    ///
    /// ```js
    /// const { description = 'Bad Request', httpExceptionOptions } =
    ///   HttpException.extractDescriptionAndOptionsFrom(descriptionOrOptions);
    /// super(HttpException.createBody(objectOrError, description, 400, options?.errorCode), 400, options);
    /// ```
    pub fn builtin(status: u16, default_description: &str, args: &[Value]) -> Thrown {
        let object_or_error = args.first().cloned().unwrap_or(Value::Undefined);
        let description_or_options = args.get(1).cloned().unwrap_or(Value::Undefined);
        let (description, options) = match &description_or_options {
            // The parameter's default value applies to `undefined` only.
            Value::Undefined => (Value::str(default_description), None),
            Value::String(_) => (description_or_options.clone(), None),
            other => {
                let description = match other {
                    Value::Null => Value::Undefined,
                    _ => other
                        .get(&JsString::from("description"))
                        .unwrap_or(Value::Undefined),
                };
                let description = match description {
                    Value::Undefined => Value::str(default_description),
                    found => found,
                };
                (description, Some(other.clone()))
            }
        };
        let error_code = options.as_ref().and_then(error_code);
        let response = create_body(object_or_error, description, status, error_code);
        // `HttpException` keeps `options.errorCode` as well, for a response that is not an
        // object.
        Thrown::http_exception(response, status, options.as_ref())
    }

    /// An `http-errors` error from Express or body-parser, as Nest's `mapException`
    /// turns it into `new HttpException(message, status)`.
    pub fn http_error(status: u16, message: &str) -> Thrown {
        Thrown::http_exception(Value::str(message), status, None)
    }

    /// `new BadRequestException(message)`
    pub fn bad_request_message(message: Value) -> Thrown {
        Thrown::builtin(400, "Bad Request", &[message])
    }

    pub fn unsupported(what: String) -> Thrown {
        Thrown::Unsupported(what)
    }

    /// The status and body `BaseExceptionFilter` replies with.
    pub fn reply(&self) -> (u16, Value) {
        match self {
            Thrown::Http { status, body } => (*status, body.clone()),
            Thrown::Error(_) | Thrown::Unsupported(_) => (
                500,
                Value::object(vec![
                    ("statusCode", Value::Number(500.0)),
                    ("message", Value::str("Internal server error")),
                ]),
            ),
        }
    }

    /// `"<status> <JSON body>"`, for tests and logs.
    pub fn describe(&self) -> String {
        let (status, body) = self.reply();
        let body = match json::stringify(&body) {
            Ok(Some(text)) => text.to_string_lossy(),
            Ok(None) => "undefined".to_owned(),
            Err(error) => error.to_string(),
        };
        format!("{status} {body}")
    }
}

/// `options?.errorCode`, if truthy.
fn error_code(options: &Value) -> Option<Value> {
    if options.is_nullish() {
        return None;
    }
    options
        .get(&JsString::from("errorCode"))
        .ok()
        .filter(Value::truthy)
}

/// `HttpException.createBody(arg0, arg1, statusCode, errorCode)`
fn create_body(arg0: Value, arg1: Value, status: u16, error_code: Option<Value>) -> Value {
    let mut body = Object::new();
    if !arg0.truthy() {
        body.set(JsString::from("message"), arg1);
    } else if matches!(arg0, Value::String(_) | Value::Array(_) | Value::Number(_)) {
        body.set(JsString::from("message"), arg0);
        body.set(JsString::from("error"), arg1);
    } else {
        return arg0;
    }
    body.set(
        JsString::from("statusCode"),
        Value::Number(f64::from(status)),
    );
    if let Some(code) = error_code {
        body.set(JsString::from("errorCode"), code);
    }
    Value::from_object(body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_exception_bodies() {
        let describe = |thrown: Thrown| thrown.describe();
        assert_eq!(
            describe(Thrown::builtin(404, "Not Found", &[])),
            r#"404 {"message":"Not Found","statusCode":404}"#
        );
        assert_eq!(
            describe(Thrown::builtin(
                404,
                "Not Found",
                &[Value::str("Cannot GET /x")]
            )),
            r#"404 {"message":"Cannot GET /x","error":"Not Found","statusCode":404}"#
        );
        assert_eq!(
            describe(Thrown::builtin(
                401,
                "Unauthorized",
                &[Value::str("a"), Value::str("b")]
            )),
            r#"401 {"message":"a","error":"b","statusCode":401}"#
        );
        let options = Value::object(vec![
            ("description", Value::str("Missing")),
            ("errorCode", Value::str("E1")),
        ]);
        assert_eq!(
            describe(Thrown::builtin(
                404,
                "Not Found",
                &[Value::str("m"), options]
            )),
            r#"404 {"message":"m","error":"Missing","statusCode":404,"errorCode":"E1"}"#
        );
        assert_eq!(
            describe(Thrown::builtin(400, "Bad Request", &[Value::str("")])),
            r#"400 {"message":"Bad Request","statusCode":400}"#
        );
        let custom = Value::object(vec![("reason", Value::str("no"))]);
        assert_eq!(
            describe(Thrown::builtin(403, "Forbidden", &[custom])),
            r#"403 {"reason":"no"}"#
        );
        assert_eq!(
            describe(Thrown::builtin(400, "Bad Request", &[Value::Bool(true)])),
            r#"400 {"statusCode":400,"message":true}"#
        );
    }

    #[test]
    fn http_exception_and_unknown_errors() {
        assert_eq!(
            Thrown::http_exception(Value::str("teapot"), 418, None).describe(),
            r#"418 {"statusCode":418,"message":"teapot"}"#
        );
        assert_eq!(
            Thrown::Error("TypeError: x".into()).describe(),
            r#"500 {"statusCode":500,"message":"Internal server error"}"#
        );
    }
}
