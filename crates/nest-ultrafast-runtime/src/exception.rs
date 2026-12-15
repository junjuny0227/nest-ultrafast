//! What a handler (or the request pipeline before it) throws, and how Nest's built-in
//! exception filter answers it.

use std::sync::Arc;

use crate::js::{JsString, Object, TypeError, Value, json};

/// A thrown value, already reduced to what the reply needs.
#[derive(Clone, Debug)]
pub enum Thrown {
    /// An `HttpException` (or subclass): `body` is what `BaseExceptionFilter` passes to
    /// `reply(response, body, status)`, `response` what `getResponse()` returns and
    /// `class` the exception's class (`NotFoundException`).
    Http {
        status: u16,
        body: Value,
        response: Value,
        class: &'static str,
    },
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
        Thrown::http_exception_of("HttpException", response, status, options)
    }

    /// `new <class>(...)` of an HttpException class whose constructor passed `response`
    /// to `HttpException`'s.
    fn http_exception_of(
        class: &'static str,
        response: Value,
        status: u16,
        options: Option<&Value>,
    ) -> Thrown {
        let body = if response.is_object() {
            response.clone()
        } else {
            let mut body = Object::new();
            body.set(
                JsString::from("statusCode"),
                Value::Number(f64::from(status)),
            );
            body.set(JsString::from("message"), response.clone());
            if let Some(code) = options.and_then(error_code) {
                body.set(JsString::from("errorCode"), code);
            }
            Value::from_object(body)
        };
        Thrown::Http {
            status,
            body,
            response,
            class,
        }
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
        Thrown::http_exception_of(builtin_class(status), response, status, options.as_ref())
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

    /// `throw new Error(message)` (`TypeError`, `RangeError`): the first line of its stack
    /// as V8 writes it, the name alone when the message is empty.
    pub fn new_error(class: &str, message: Option<&Value>) -> Result<Thrown, Thrown> {
        let message = match message {
            None | Some(Value::Undefined) => String::new(),
            Some(value) => value.to_js_string()?.to_string_lossy(),
        };
        Ok(Thrown::Error(if message.is_empty() {
            class.to_owned()
        } else {
            format!("{class}: {message}")
        }))
    }

    /// Whether application code can catch it: every error JavaScript code could catch in
    /// Node, but not a refusal of nest-ultrafast, which must reach the client as one.
    pub fn catchable(&self) -> bool {
        !matches!(self, Thrown::Unsupported(_))
    }

    /// `error instanceof <name>` for a class of the error's prototype chain: its own
    /// class, `HttpException`, `IntrinsicException` and `Error` for an HttpException;
    /// the class its first line names (`TypeError: ...`) and `Error` for another error.
    pub fn is_instance_of(&self, name: &str) -> bool {
        match self {
            Thrown::Http { class, .. } => {
                name == *class || ["HttpException", "IntrinsicException", "Error"].contains(&name)
            }
            Thrown::Error(text) => {
                let class = error_class(text);
                name == "Error"
                    || name == class
                    // jsonwebtoken's `TokenExpiredError` and `NotBeforeError` extend its
                    // `JsonWebTokenError`.
                    || (name == "JsonWebTokenError"
                        && matches!(class, "TokenExpiredError" | "NotBeforeError"))
            }
            Thrown::Unsupported(_) => false,
        }
    }

    /// `e.getStatus()`, `e.getResponse()`, `e.message`, `e.name` of an HttpException.
    pub fn read(&self, read: CaughtRead) -> Result<Value, Thrown> {
        let Thrown::Http {
            status,
            response,
            class,
            ..
        } = self
        else {
            return Err(Thrown::Unsupported(
                "reading a caught error that is no HttpException".to_owned(),
            ));
        };
        Ok(match read {
            CaughtRead::Status => Value::Number(f64::from(*status)),
            CaughtRead::Response => response.clone(),
            CaughtRead::Message => http_exception_message(response, class),
            CaughtRead::Name => Value::str(class),
        })
    }

    /// The status and body `BaseExceptionFilter` replies with.
    pub fn reply(&self) -> (u16, Value) {
        match self {
            Thrown::Http { status, body, .. } => (*status, body.clone()),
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

/// What [`Thrown::read`] reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaughtRead {
    Status,
    Response,
    Message,
    Name,
}

/// How a `try` block (or its `catch` or `finally` block) of generated code ended
/// without an error: at its end, by a `return`, or by a `break`/`continue` to the
/// enclosing statement numbered `jump` (the native backend's labels).
#[derive(Debug)]
pub enum Completion {
    Normal,
    Return(Value),
    Jump(u32),
}

/// The value a `catch (e)` binding holds: an object that is the error.
pub fn caught(thrown: Thrown) -> Value {
    Value::from_object(Object::caught(Arc::new(thrown)))
}

/// What `throw value` throws: the error a caught value holds.
pub fn rethrown(value: &Value) -> Thrown {
    match value {
        Value::Object(object) => match object.borrow().thrown() {
            Some(thrown) => (**thrown).clone(),
            None => Thrown::Unsupported("throwing a value that is not an error".to_owned()),
        },
        _ => Thrown::Unsupported("throwing a value that is not an error".to_owned()),
    }
}

/// The error a caught value holds, for [`Thrown::read`] and `instanceof`.
pub fn caught_error(value: &Value) -> Option<Arc<Thrown>> {
    match value {
        Value::Object(object) => object.borrow().thrown().cloned(),
        _ => None,
    }
}

/// The JavaScript class of an error that is no HttpException, from its first line
/// (`TypeError: ...`): one of the standard ones or of jsonwebtoken's (only
/// `packages::jwt` makes those), else plain `Error`.
fn error_class(text: &str) -> &str {
    let head = text.lines().next().unwrap_or("");
    let name = head.split_once(": ").map_or(head, |(name, _)| name);
    match name {
        "TypeError" | "RangeError" | "SyntaxError" | "ReferenceError" | "URIError"
        | "EvalError" | "JsonWebTokenError" | "TokenExpiredError" | "NotBeforeError" => name,
        _ => "Error",
    }
}

/// The class of `new XException(...)` of `@nestjs/common` by its status (each built-in
/// subclass has its own).
fn builtin_class(status: u16) -> &'static str {
    match status {
        400 => "BadRequestException",
        401 => "UnauthorizedException",
        403 => "ForbiddenException",
        404 => "NotFoundException",
        405 => "MethodNotAllowedException",
        406 => "NotAcceptableException",
        408 => "RequestTimeoutException",
        409 => "ConflictException",
        410 => "GoneException",
        412 => "PreconditionFailedException",
        413 => "PayloadTooLargeException",
        415 => "UnsupportedMediaTypeException",
        418 => "ImATeapotException",
        421 => "MisdirectedException",
        422 => "UnprocessableEntityException",
        500 => "InternalServerErrorException",
        501 => "NotImplementedException",
        502 => "BadGatewayException",
        503 => "ServiceUnavailableException",
        504 => "GatewayTimeoutException",
        505 => "HttpVersionNotSupportedException",
        _ => "HttpException",
    }
}

/// `HttpException.initMessage()`: the response if it is a string, else its `message`
/// if that is a string, else the words of the class name
/// (`constructor.name.match(/[A-Z][a-z]+|[0-9]+/g)?.join(' ') ?? 'Error'`).
fn http_exception_message(response: &Value, class: &str) -> Value {
    if let Value::String(_) = response {
        return response.clone();
    }
    if matches!(response, Value::Object(_) | Value::Array(_))
        && let Ok(message @ Value::String(_)) = response.get(&JsString::from("message"))
    {
        return message;
    }
    let bytes = class.as_bytes();
    let mut words = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let start = i;
        if bytes[i].is_ascii_uppercase() && bytes.get(i + 1).is_some_and(u8::is_ascii_lowercase) {
            i += 1;
            while bytes.get(i).is_some_and(u8::is_ascii_lowercase) {
                i += 1;
            }
        } else if bytes[i].is_ascii_digit() {
            while bytes.get(i).is_some_and(u8::is_ascii_digit) {
                i += 1;
            }
        } else {
            i += 1;
            continue;
        }
        words.push(&class[start..i]);
    }
    if words.is_empty() {
        Value::str("Error")
    } else {
        Value::str(&words.join(" "))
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
    fn caught_exceptions_read_like_nest() {
        let read = |thrown: &Thrown, what| match thrown.read(what) {
            Ok(Value::String(text)) => text.to_string_lossy(),
            Ok(Value::Number(n)) => n.to_string(),
            other => format!("{other:?}"),
        };
        let not_found = Thrown::builtin(404, "Not Found", &[]);
        assert_eq!(read(&not_found, CaughtRead::Message), "Not Found");
        assert_eq!(read(&not_found, CaughtRead::Name), "NotFoundException");
        assert_eq!(read(&not_found, CaughtRead::Status), "404");
        let list = Thrown::builtin(400, "Bad Request", &[Value::array(Vec::new())]);
        assert_eq!(read(&list, CaughtRead::Message), "Bad Request Exception");
        let teapot = Thrown::builtin(418, "I'm a teapot", &[Value::object(vec![])]);
        assert_eq!(read(&teapot, CaughtRead::Message), "Im Teapot Exception");
        let plain =
            Thrown::http_exception(Value::object(vec![("code", Value::Number(7.0))]), 403, None);
        assert_eq!(read(&plain, CaughtRead::Message), "Http Exception");
        assert!(plain.is_instance_of("HttpException") && plain.is_instance_of("Error"));
        assert!(!plain.is_instance_of("ForbiddenException"));
        assert!(not_found.is_instance_of("NotFoundException"));
        let type_error = Thrown::Error("TypeError: x: y".to_owned());
        assert!(type_error.is_instance_of("TypeError") && type_error.is_instance_of("Error"));
        assert!(
            !type_error.is_instance_of("RangeError") && !type_error.is_instance_of("HttpException")
        );
        assert!(Thrown::Error("Error".to_owned()).is_instance_of("Error"));
        let expired = Thrown::Error("TokenExpiredError: jwt expired".to_owned());
        assert!(
            expired.is_instance_of("TokenExpiredError")
                && expired.is_instance_of("JsonWebTokenError")
        );
        assert!(expired.is_instance_of("Error") && !expired.is_instance_of("NotBeforeError"));
        let invalid = Thrown::Error("JsonWebTokenError: invalid signature".to_owned());
        assert!(
            invalid.is_instance_of("JsonWebTokenError")
                && !invalid.is_instance_of("TokenExpiredError")
        );
        assert!(!Thrown::Unsupported("x".to_owned()).catchable());
        let made = Thrown::new_error("Error", Some(&Value::str(""))).ok();
        assert!(matches!(made, Some(Thrown::Error(text)) if text == "Error"));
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
