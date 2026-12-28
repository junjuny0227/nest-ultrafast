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
        /// Its `options` property: the options object it was made with (`{}` for a
        /// built-in subclass given a description), else `undefined`.
        options: Value,
    },
    /// Any other error, a `TypeError` for example. Nest answers
    /// `{"statusCode":500,"message":"Internal server error"}` and logs it.
    Error(JsError),
    /// A string thrown or rejected with instead of an `Error`: eventemitter2's
    /// `emitAsync('error')` without an `'error'` listener rejects with
    /// `"Uncaught, unspecified 'error' event."`. It is no instance of any class,
    /// `String(e)` is the string itself and its `message`, `name` are `undefined`.
    String(JsString),
    /// Request input that nest-ultrafast cannot handle the way Node would. It answers a
    /// 500 and logs why, instead of answering something different from Nest.
    Unsupported(String),
    /// The process ends with this status, as Nest's `ExceptionsZone` ends it with
    /// `process.exit(1)` ([`crate::boot::exit`]): no `catch`, `finally` or other code of
    /// the application runs after it; the binary's entry point exits with it
    /// ([`crate::boot::finish`]).
    Exit(u8),
}

impl From<TypeError> for Thrown {
    fn from(error: TypeError) -> Self {
        if error.is_overflow() {
            return crate::stack::overflow();
        }
        match error.refused() {
            Some(what) => Thrown::Unsupported(what.to_owned()),
            None => Thrown::error(error.to_string()),
        }
    }
}

/// An error that is no HttpException: its text, and whether that text is Node's exactly.
///
/// Exact are the errors whose text comes from the application or from a package's
/// source that nest-ultrafast ports with its messages: `new Error(message)` (and the
/// other standard classes) of the application, jsonwebtoken's and passport's errors,
/// `ConfigService.getOrThrow()`'s. Not exact are the errors whose text V8 composes (a
/// `TypeError` of a property read, `x is not a function`), which the runtime words as
/// V8 does for the cases it knows but does not prove: reading their text is refused
/// (500 + log) rather than answered with a text that could differ.
#[derive(Clone, Debug)]
pub struct JsError {
    text: String,
    exact: bool,
    /// Own enumerable properties `util.inspect` shows after the stack, with their
    /// inspected value (`expiredAt` of jsonwebtoken's `TokenExpiredError`).
    shown: Vec<(&'static str, Shown)>,
    /// Why `util.inspect` of it is not reproduced although its text is (TypeORM's
    /// `QueryFailedError` lists the driver's error and its fields after its stack):
    /// printing it is refused.
    unprintable: Option<&'static str>,
    /// The class of a package's error whose text does not name it (Prisma's
    /// `PrismaClientKnownRequestError`), for `instanceof`.
    class: Option<&'static str>,
    /// Its own enumerable properties when the runtime reproduces them (an object, in
    /// their order): what `JSON.stringify` writes and property reads give.
    fields: Option<Value>,
    /// Made by the application's own `new Error(...)` (`TypeError`, ...; [`Thrown::new_error`]),
    /// so the first frame of its V8 stack is the application's code, with a `line:column`.
    /// An error a built-in throws (`JSON.parse`'s `SyntaxError`) starts with a frame
    /// without one (`at JSON.parse (<anonymous>)`); a package's or the runtime's error is
    /// not counted as either.
    app_made: bool,
}

impl JsError {
    /// The first line of its stack as V8 writes it, with the further lines of a message
    /// over several lines (`TypeError: message`, the name alone for an empty message):
    /// also `String(error)`.
    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn is_exact(&self) -> bool {
        self.exact
    }

    /// Why printing it with `util.inspect` is refused, if it is.
    pub fn unprintable(&self) -> Option<&'static str> {
        self.unprintable
    }

    /// Whether `util.inspect` shows properties after its stack ([`Thrown::showing`]).
    pub fn has_shown(&self) -> bool {
        self.exact && !self.shown.is_empty()
    }

    /// Whether the application's own `new Error(...)` made it (see the field).
    pub fn is_app_made(&self) -> bool {
        self.app_made
    }

    /// `name` and `message`: the text before and after its first `": "` (no class
    /// name of an error the runtime makes has one).
    fn name_and_message(&self) -> (&str, &str) {
        let (name, message) = self.text.split_once(": ").unwrap_or((&self.text, ""));
        // Node puts an error's code behind its name in `toString()` and in the stack only.
        (
            name.split_once(" [").map_or(name, |(name, _)| name),
            message,
        )
    }
}

impl std::fmt::Display for JsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.text)
    }
}

/// What [`Thrown::printed`] gives: an error's text before V8's stack frames, then the own
/// enumerable properties `util.inspect` lists after them.
pub struct Printed {
    pub header: String,
    pub entries: Vec<(&'static str, Shown)>,
}

/// The value of a property of [`Printed`].
#[derive(Clone, Debug)]
pub enum Shown {
    Value(Value),
    /// Already inspected (a `Date`).
    Inspected(String),
}

impl Thrown {
    /// `new HttpException(response, status, options)`
    pub fn http_exception(response: Value, status: u16, options: Option<&Value>) -> Thrown {
        Thrown::http_exception_of("HttpException", response, status, options)
    }

    /// `new <class>(...)` of an HttpException class whose constructor passed `response`
    /// to `HttpException`'s. `body` is what `BaseExceptionFilter` answers: the response
    /// when it is an object, else `{ statusCode, message }` and, from `@nestjs/core`
    /// 12.0.2 ([`crate::releases::Releases::filter_error_code`]), the exception's
    /// `errorCode`.
    fn http_exception_of(
        class: &'static str,
        response: Value,
        status: u16,
        options: Option<&Value>,
    ) -> Thrown {
        let shown_options = options.cloned().unwrap_or(Value::Undefined);
        let body = if response.is_object() {
            response.clone()
        } else {
            let mut body = Object::new();
            body.set(
                JsString::from("statusCode"),
                Value::Number(f64::from(status)),
            );
            body.set(JsString::from("message"), response.clone());
            if let Some(code) = options
                .filter(|_| crate::releases::get().filter_error_code)
                .and_then(error_code)
            {
                body.set(JsString::from("errorCode"), code);
            }
            Value::from_object(body)
        };
        Thrown::Http {
            status,
            body,
            response,
            class,
            options: shown_options,
        }
    }

    /// `new <class>(message, status)` of a package's HttpException class whose
    /// constructor passes `HttpException` a string and a status
    /// (`ThrottlerException` of @nestjs/throttler).
    pub fn package_http(class: &'static str, message: &str, status: u16) -> Thrown {
        Thrown::http_exception_of(class, Value::str(message), status, None)
    }

    /// `new BadRequestException(objectOrError, descriptionOrOptions)` and the other
    /// built-in subclasses, which share one constructor shape:
    ///
    /// ```js
    /// const { description = 'Bad Request', httpExceptionOptions } =
    ///   HttpException.extractDescriptionAndOptionsFrom(descriptionOrOptions);
    /// super(HttpException.createBody(objectOrError, description, 400, options?.errorCode), 400, options);
    /// ```
    ///
    /// Before `@nestjs/common` 12.0.2 the body leaves `errorCode` out
    /// ([`crate::releases::Releases::builtin_error_code`]); the exception keeps it.
    pub fn builtin(status: u16, default_description: &str, args: &[Value]) -> Thrown {
        let object_or_error = args.first().cloned().unwrap_or(Value::Undefined);
        let description_or_options = args.get(1).cloned().unwrap_or(Value::Undefined);
        // `extractDescriptionAndOptionsFrom`: `httpExceptionOptions` is `{}` for a
        // description string, else the argument itself.
        let (description, options) = match &description_or_options {
            // The parameter's default value applies to `undefined` only.
            Value::Undefined => (
                Value::str(default_description),
                Some(Value::from_object(Object::new())),
            ),
            Value::String(_) => (
                description_or_options.clone(),
                Some(Value::from_object(Object::new())),
            ),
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
        // `@nestjs/common` before 12.0.2 calls `createBody()` without the error code.
        let error_code = options
            .as_ref()
            .filter(|_| crate::releases::get().builtin_error_code)
            .and_then(error_code);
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

    /// An error whose text (`TypeError: message`) V8 or the runtime composes: not exact.
    pub fn error(text: impl Into<String>) -> Thrown {
        Thrown::Error(JsError {
            text: text.into(),
            exact: false,
            shown: Vec::new(),
            unprintable: None,
            class: None,
            fields: None,
            app_made: false,
        })
    }

    /// `new WsException(error)` of `@nestjs/websockets`. It sets its message after V8 made
    /// the stack, so the stack does not show it: printing one is refused.
    pub fn ws_exception(error: Value) -> Thrown {
        // The words of the class's name.
        Thrown::ws_exception_of(error, "Ws Exception")
    }

    /// The same of a class that extends it: `words` are those of its name.
    pub fn ws_exception_of(error: Value, words: &str) -> Thrown {
        let message = match &error {
            Value::String(text) => text.to_string_lossy(),
            _ => match error.get(&JsString::from("message")) {
                Ok(Value::String(text)) if error.is_object() => text.to_string_lossy(),
                _ => words.to_owned(),
            },
        };
        let fields = Value::object(vec![("error", error), ("message", Value::str(&message))]);
        let text = if message.is_empty() {
            "Error".to_owned()
        } else {
            format!("Error: {message}")
        };
        match Thrown::exact_error(text)
            .unprintable("its stack has no message, and its `error` is an own property")
        {
            Thrown::Error(made) => Thrown::Error(JsError {
                class: Some("WsException"),
                fields: Some(fields),
                ..made
            }),
            other => other,
        }
    }

    /// Whether it is known to have no property `data`: Nest's exceptions, JavaScript's own
    /// errors, and those of a package whose properties are all known.
    #[cfg(feature = "socketio")]
    pub(crate) fn has_no_data(&self) -> bool {
        match self {
            Thrown::Http { .. } | Thrown::String(_) => true,
            Thrown::Error(error) => {
                error.class == Some("WsException")
                    || (error.exact
                        && error.unprintable.is_none()
                        && error.class.is_none()
                        && error.fields.is_none()
                        && error.shown.iter().all(|(name, _)| *name != "data"))
            }
            Thrown::Unsupported(_) | Thrown::Exit(_) => false,
        }
    }

    /// `exception.getError()` of a `WsException`, `None` for anything else.
    pub fn ws_error(&self) -> Option<Value> {
        match self {
            Thrown::Error(error) if error.class == Some("WsException") => {
                let fields = error.fields.as_ref()?;
                fields.get(&JsString::from("error")).ok()
            }
            _ => None,
        }
    }

    /// An error of a package's class `class` whose own enumerable properties `fields`
    /// (an object) are reproduced: `instanceof class` and `instanceof Error` hold, and
    /// `JSON.stringify` and reads of those properties give them (`name` among them).
    pub fn with_fields(self, class: &'static str, fields: Value) -> Thrown {
        match self {
            Thrown::Error(error) => Thrown::Error(JsError {
                class: Some(class),
                fields: Some(fields),
                ..error
            }),
            other => other,
        }
    }

    /// The own enumerable properties of an error that has reproduced ones.
    pub fn fields(&self) -> Option<&Value> {
        match self {
            Thrown::Error(error) => error.fields.as_ref(),
            _ => None,
        }
    }

    /// An error whose text is Node's exactly (see [`JsError`]).
    pub fn exact_error(text: impl Into<String>) -> Thrown {
        Thrown::error(text).exactly()
    }

    /// An error of Node's own (`NodeError`): `code` is in its `String()` and its stack, and
    /// is its one enumerable property.
    pub fn node_error(class: &str, code: &'static str, message: &str) -> Thrown {
        match Thrown::exact_error(format!("{class} [{code}]: {message}"))
            .showing("code", format!("'{code}'"))
        {
            Thrown::Error(error) => Thrown::Error(JsError {
                fields: Some(Value::object(vec![("code", Value::str(code))])),
                ..error
            }),
            other => other,
        }
    }

    /// The same, with an error's text marked exact: for the errors of a package whose
    /// messages the runtime ports and compares with Node.
    pub fn exactly(self) -> Thrown {
        match self {
            Thrown::Error(error) => Thrown::Error(JsError {
                exact: true,
                ..error
            }),
            other => other,
        }
    }

    /// The same, with `util.inspect` of it refused (`why`): its own properties are not
    /// reproduced.
    pub fn unprintable(self, why: &'static str) -> Thrown {
        match self {
            Thrown::Error(error) => Thrown::Error(JsError {
                unprintable: Some(why),
                ..error
            }),
            other => other,
        }
    }

    /// The same, with an own property `util.inspect` shows after the stack.
    pub fn showing(self, key: &'static str, inspected: String) -> Thrown {
        match self {
            Thrown::Error(mut error) => {
                error.shown.push((key, Shown::Inspected(inspected)));
                Thrown::Error(error)
            }
            other => other,
        }
    }

    /// The same with a value, which is inspected where the error is printed.
    pub fn showing_value(self, key: &'static str, value: Value) -> Thrown {
        match self {
            Thrown::Error(mut error) => {
                error.shown.push((key, Shown::Value(value)));
                Thrown::Error(error)
            }
            other => other,
        }
    }

    /// `throw new Error(message)` (`TypeError`, `RangeError`): the first line of its stack
    /// as V8 writes it, the name alone when the message is empty.
    pub fn new_error(class: &str, message: Option<&Value>) -> Result<Thrown, Thrown> {
        let message = match message {
            None | Some(Value::Undefined) => String::new(),
            Some(value) => value.to_js_string()?.to_string_lossy(),
        };
        let error = Thrown::exact_error(if message.is_empty() {
            class.to_owned()
        } else {
            format!("{class}: {message}")
        });
        Ok(match error {
            Thrown::Error(error) => Thrown::Error(JsError {
                app_made: true,
                ..error
            }),
            other => other,
        })
    }

    /// Whether application code can catch it: every error JavaScript code could catch in
    /// Node, but not a refusal of nest-ultrafast, which must reach the client as one, nor
    /// the end of the process.
    pub fn catchable(&self) -> bool {
        !matches!(self, Thrown::Unsupported(_) | Thrown::Exit(_))
    }

    /// `error instanceof <name>` for a class of the error's prototype chain: its own
    /// class, `HttpException`, `IntrinsicException` and `Error` for an HttpException;
    /// the class its first line names (`TypeError: ...`) and `Error` for another error.
    pub fn is_instance_of(&self, name: &str) -> bool {
        match self {
            Thrown::Http { class, .. } => {
                name == *class || ["HttpException", "IntrinsicException", "Error"].contains(&name)
            }
            Thrown::Error(error) => {
                let class = error_class(error.text());
                name == "Error"
                    || name == class
                    || error.class == Some(name)
                    // jsonwebtoken's `TokenExpiredError` and `NotBeforeError` extend its
                    // `JsonWebTokenError`.
                    || (name == "JsonWebTokenError"
                        && matches!(class, "TokenExpiredError" | "NotBeforeError"))
            }
            Thrown::String(_) | Thrown::Unsupported(_) | Thrown::Exit(_) => false,
        }
    }

    /// `e.getStatus()`, `e.getResponse()` of an HttpException; `e.message`, `e.name`,
    /// `String(e)` and `e.stack` (for a `Logger` line) of an error whose text is exact.
    /// Reading the text of another error is refused: never a text that could differ.
    pub fn read(self: &Arc<Self>, read: CaughtRead) -> Result<Value, Thrown> {
        match &**self {
            Thrown::Http {
                status,
                response,
                class,
                ..
            } => Ok(match read {
                CaughtRead::Status => Value::Number(f64::from(*status)),
                CaughtRead::Response => response.clone(),
                CaughtRead::Message => http_exception_message(response, class),
                CaughtRead::Name => Value::str(class),
                CaughtRead::String => Value::str(&self.text().unwrap_or_default()),
                CaughtRead::Stack => Value::from_object(Object::caught_stack(Arc::clone(self))),
            }),
            Thrown::Error(error) => {
                if matches!(read, CaughtRead::Status | CaughtRead::Response) {
                    return Err(Thrown::Unsupported(
                        "reading a caught error that is no HttpException".to_owned(),
                    ));
                }
                if let (CaughtRead::Name, Some(fields)) = (read, &error.fields)
                    && let Some(name) = own_field(fields, "name")
                {
                    return Ok(name);
                }
                if !error.exact {
                    return Err(Thrown::Unsupported(not_reproduced(error)));
                }
                let (name, message) = error.name_and_message();
                Ok(match read {
                    CaughtRead::Message => Value::str(message),
                    CaughtRead::Name => Value::str(name),
                    CaughtRead::String => Value::str(&error.text),
                    _ => Value::from_object(Object::caught_stack(Arc::clone(self))),
                })
            }
            Thrown::String(text) => match read {
                // `String.prototype` has neither property.
                CaughtRead::Message | CaughtRead::Name => Ok(Value::Undefined),
                CaughtRead::String => Ok(Value::String(text.clone())),
                // Node: `e.getStatus is not a function` (V8's text); the stack only a
                // `Logger` line prints.
                CaughtRead::Status | CaughtRead::Response | CaughtRead::Stack => {
                    Err(Thrown::Unsupported(format!(
                        "reading a caught string (`{text}`) as an HttpException or by its stack"
                    )))
                }
            },
            Thrown::Unsupported(_) | Thrown::Exit(_) => Err(Thrown::Unsupported(
                "reading a value that is not a caught error".to_owned(),
            )),
        }
    }

    /// `String(e)` (`Error.prototype.toString`), which is also the first line(s) of V8's
    /// stack of these errors: `None` where the text is not reproduced.
    pub fn text(&self) -> Option<String> {
        match self {
            Thrown::Http {
                response, class, ..
            } => {
                let message = http_exception_message(response, class);
                let message = match &message {
                    Value::String(text) => text.to_string_lossy(),
                    _ => String::new(),
                };
                Some(if message.is_empty() {
                    (*class).to_owned()
                } else {
                    format!("{class}: {message}")
                })
            }
            Thrown::Error(error) if error.exact => Some(error.text.clone()),
            // A string's own text is read by [`Thrown::read`]: this is an error's.
            Thrown::Error(_) | Thrown::String(_) | Thrown::Unsupported(_) | Thrown::Exit(_) => None,
        }
    }

    /// What `util.inspect(e)` prints for the error, without V8's stack frames (which a
    /// binary has none of, docs/diagnostics.md#known-differences): `None` where the text
    /// is not reproduced. An HttpException lists `response`, `status`, `options`,
    /// `cause` and `errorCode` after its stack (Nest 12's own properties; `message` and
    /// `name` are left out because the stack shows them).
    pub fn printed(&self) -> Option<Printed> {
        let header = self.text()?;
        let entries = match self {
            Thrown::Http {
                status,
                response,
                options,
                ..
            } => {
                // `initCause()` and `initErrorCode()`: only a truthy option is copied.
                let option = |key: &str| {
                    if options.is_nullish() {
                        return Value::Undefined;
                    }
                    options
                        .get(&JsString::from(key))
                        .ok()
                        .filter(Value::truthy)
                        .unwrap_or(Value::Undefined)
                };
                vec![
                    ("response", Shown::Value(response.clone())),
                    ("status", Shown::Value(Value::Number(f64::from(*status)))),
                    ("options", Shown::Value(options.clone())),
                    ("cause", Shown::Value(option("cause"))),
                    ("errorCode", Shown::Value(option("errorCode"))),
                ]
            }
            Thrown::Error(error) if error.unprintable.is_some() => return None,
            Thrown::Error(error) => error
                .shown
                .iter()
                .map(|(key, shown)| (*key, shown.clone()))
                .collect(),
            Thrown::String(_) | Thrown::Unsupported(_) | Thrown::Exit(_) => return None,
        };
        Some(Printed { header, entries })
    }

    /// The error for a line of nest-ultrafast's own (a start that failed): its text where
    /// it is Node's (`TypeError: JwtStrategy requires a secret or key`), else what
    /// nest-ultrafast knows of it, said to be so.
    pub fn report(&self) -> String {
        match self {
            Thrown::Http { .. } => self.text().unwrap_or_default(),
            Thrown::Error(error) if error.exact => error.text.clone(),
            Thrown::Error(error) => format!(
                "{} (nest-ultrafast's wording: Node's text may differ)",
                error.text
            ),
            Thrown::String(text) => format!("{text} (a string thrown instead of an Error)"),
            Thrown::Unsupported(what) => format!("nest-ultrafast does not support {what} yet"),
            Thrown::Exit(status) => format!("the end of the process (status {status})"),
        }
    }

    /// The status and body `BaseExceptionFilter` replies with.
    pub fn reply(&self) -> (u16, Value) {
        match self {
            Thrown::Http { status, body, .. } => (*status, body.clone()),
            Thrown::Error(_) | Thrown::String(_) | Thrown::Unsupported(_) | Thrown::Exit(_) => (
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
    /// `String(e)`, `` `${e}` ``, `e.toString()`
    String,
    /// `e.stack`, which only a `Logger` line may print (as a stack, without its frames)
    Stack,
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

/// Why reading the text of `error` is refused.
/// The own property `key` of a plain object, if it has one.
pub fn own_field(object: &Value, key: &str) -> Option<Value> {
    match object {
        Value::Object(object) => object
            .borrow()
            .entries()
            .find(|(k, _)| k.eq_str(key))
            .map(|(_, v)| v.clone()),
        _ => None,
    }
}

fn not_reproduced(error: &JsError) -> String {
    format!(
        "reading the text of a caught error whose text V8 (or a package nest-ultrafast does not port) composes; the runtime's own wording is `{}`",
        error.text
    )
}

/// The JavaScript class of an error that is no HttpException, from its first line
/// (`TypeError: ...`): one of the standard ones or of jsonwebtoken's (only
/// `packages::jwt` makes those), else plain `Error`.
fn error_class(text: &str) -> &str {
    let head = text.lines().next().unwrap_or("");
    let name = head.split_once(": ").map_or(head, |(name, _)| name);
    // Node's errors put their code after the name: `TypeError [ERR_INVALID_ARG_TYPE]: ...`.
    let name = name.split_once(" [").map_or(name, |(name, _)| name);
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

    /// R3: before `@nestjs/common` 12.0.2 the built-in subclasses leave `errorCode` out
    /// of the body (`HttpException` itself and the exception's own field keep it).
    #[test]
    fn builtin_error_code_follows_the_installed_release() {
        use crate::releases::{self, Releases};
        let thrown = |status: u16, description: &str| {
            let options = Value::object(vec![("errorCode", Value::str("E_GONE"))]);
            Thrown::builtin(status, description, &[Value::str("gone"), options]).describe()
        };
        let old = Releases {
            builtin_error_code: false,
            ..Releases::LATEST
        };
        assert_eq!(
            thrown(404, "Not Found"),
            r#"404 {"message":"gone","error":"Not Found","statusCode":404,"errorCode":"E_GONE"}"#
        );
        assert_eq!(
            releases::with(old, || thrown(404, "Not Found")),
            r#"404 {"message":"gone","error":"Not Found","statusCode":404}"#
        );
        for status in [
            400, 401, 403, 404, 405, 406, 408, 409, 410, 412, 413, 415, 418, 421, 422, 500, 501,
            502, 503, 504, 505,
        ] {
            assert_ne!(builtin_class(status), "HttpException", "{status}");
            let body = releases::with(old, || thrown(status, "D"));
            assert!(!body.contains("errorCode"), "{body}");
            assert!(thrown(status, "D").contains(r#""errorCode":"E_GONE""#));
        }
        let http = || {
            let options = Value::object(vec![("errorCode", Value::str("E1"))]);
            let response = Value::object(vec![("a", Value::Number(1.0))]);
            Thrown::http_exception(response, 400, Some(&options)).describe()
        };
        assert_eq!(releases::with(old, http), http());
    }

    /// R3, core's part: before `@nestjs/core` 12.0.2 the exception filter's body of an
    /// `HttpException` with a string response has no `errorCode`; `@nestjs/common`'s
    /// switch does not change it, nor does core's change the built-in subclasses.
    #[test]
    fn filter_error_code_follows_the_installed_core() {
        use crate::releases::{self, Releases};
        let plain = || {
            let options = Value::object(vec![("errorCode", Value::str("E_HTTP"))]);
            Thrown::http_exception(Value::str("plain"), 409, Some(&options)).describe()
        };
        let core = Releases {
            filter_error_code: false,
            ..Releases::LATEST
        };
        let common = Releases {
            builtin_error_code: false,
            ..Releases::LATEST
        };
        let with_code = r#"409 {"statusCode":409,"message":"plain","errorCode":"E_HTTP"}"#;
        assert_eq!(plain(), with_code);
        assert_eq!(releases::with(common, plain), with_code);
        assert_eq!(
            releases::with(core, plain),
            r#"409 {"statusCode":409,"message":"plain"}"#
        );
        let builtin = || {
            let options = Value::object(vec![("errorCode", Value::str("E_GONE"))]);
            Thrown::builtin(404, "Not Found", &[Value::str("gone"), options]).describe()
        };
        assert_eq!(releases::with(core, builtin), builtin());
    }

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
        let read = |thrown: &Thrown, what| match Arc::new(thrown.clone()).read(what) {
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
        let type_error = Thrown::error("TypeError: x: y");
        assert!(type_error.is_instance_of("TypeError") && type_error.is_instance_of("Error"));
        assert!(
            !type_error.is_instance_of("RangeError") && !type_error.is_instance_of("HttpException")
        );
        assert!(Thrown::error("Error").is_instance_of("Error"));
        let expired = Thrown::error("TokenExpiredError: jwt expired");
        assert!(
            expired.is_instance_of("TokenExpiredError")
                && expired.is_instance_of("JsonWebTokenError")
        );
        assert!(expired.is_instance_of("Error") && !expired.is_instance_of("NotBeforeError"));
        let invalid = Thrown::error("JsonWebTokenError: invalid signature");
        assert!(
            invalid.is_instance_of("JsonWebTokenError")
                && !invalid.is_instance_of("TokenExpiredError")
        );
        assert!(!Thrown::Unsupported("x".to_owned()).catchable());
        let made = Thrown::new_error("Error", Some(&Value::str(""))).ok();
        assert!(
            matches!(made, Some(Thrown::Error(text)) if text.text() == "Error" && text.is_exact())
        );
    }

    #[test]
    fn a_caught_string_keeps_its_kind() {
        let _realm = crate::realm::enter();
        let text = "Uncaught, unspecified 'error' event.";
        let thrown = Arc::new(Thrown::String(JsString::from(text)));
        // No class of any prototype chain: `e instanceof Error` is false in Node.
        for class in ["Error", "TypeError", "HttpException", "IntrinsicException"] {
            assert!(!thrown.is_instance_of(class), "{class}");
        }
        assert!(thrown.catchable());
        // `String(e)` is the string; `e.message`, `e.name` are `undefined`.
        assert!(
            thrown
                .read(CaughtRead::String)
                .unwrap()
                .strict_equals(&Value::str(text))
        );
        for read in [CaughtRead::Message, CaughtRead::Name] {
            assert!(matches!(thrown.read(read), Ok(Value::Undefined)));
        }
        for read in [CaughtRead::Status, CaughtRead::Response, CaughtRead::Stack] {
            assert!(matches!(thrown.read(read), Err(Thrown::Unsupported(_))));
        }
        // Printing it is refused, `typeof` is `'string'`, Nest answers a 500.
        assert!(thrown.printed().is_none() && thrown.text().is_none());
        let value = caught((*thrown).clone());
        assert!(crate::js::syntax::type_of(&value).strict_equals(&Value::str("string")));
        assert!(
            crate::js::syntax::instance_of_error(&value, "Error")
                .strict_equals(&Value::Bool(false))
        );
        assert!(matches!(rethrown(&value), Thrown::String(_)));
        assert_eq!(
            thrown.describe(),
            r#"500 {"statusCode":500,"message":"Internal server error"}"#
        );
    }

    #[test]
    fn caught_error_texts_are_exact_or_refused() {
        let read = |thrown: Thrown, what| match Arc::new(thrown).read(what) {
            Ok(Value::String(text)) => Ok(text.to_string_lossy()),
            Ok(other) => panic!("{other:?}"),
            Err(Thrown::Unsupported(why)) => Err(why),
            Err(other) => panic!("{other:?}"),
        };
        let app = || Thrown::new_error("Error", Some(&Value::str("a: b"))).unwrap();
        assert_eq!(read(app(), CaughtRead::Message).unwrap(), "a: b");
        assert_eq!(read(app(), CaughtRead::Name).unwrap(), "Error");
        assert_eq!(read(app(), CaughtRead::String).unwrap(), "Error: a: b");
        let empty = || Thrown::new_error("RangeError", None).unwrap();
        assert_eq!(read(empty(), CaughtRead::Message).unwrap(), "");
        assert_eq!(read(empty(), CaughtRead::String).unwrap(), "RangeError");
        let http = Thrown::http_exception(Value::str(""), 400, None);
        assert_eq!(read(http, CaughtRead::String).unwrap(), "HttpException");
        // V8's own `TypeError`: every text read is refused, the class still tests.
        let v8 = || {
            Thrown::from(TypeError(
                "Cannot read properties of undefined (reading 'name')".to_owned(),
            ))
        };
        for what in [
            CaughtRead::Message,
            CaughtRead::Name,
            CaughtRead::String,
            CaughtRead::Stack,
        ] {
            assert!(
                read(v8(), what)
                    .unwrap_err()
                    .contains("reading the text of a caught error")
            );
        }
        assert!(v8().is_instance_of("TypeError") && v8().printed().is_none());
        assert_eq!(
            v8().report(),
            "TypeError: Cannot read properties of undefined (reading 'name') (nest-ultrafast's wording: Node's text may differ)"
        );
        // A ported package's error: exact once marked so, with what inspect shows.
        let expired = Thrown::error("TokenExpiredError: jwt expired")
            .exactly()
            .showing("expiredAt", "2020-09-13T12:36:40.000Z".to_owned());
        assert_eq!(expired.report(), "TokenExpiredError: jwt expired");
        let printed = expired.printed().unwrap();
        assert_eq!(printed.header, "TokenExpiredError: jwt expired");
        assert!(
            matches!(&printed.entries[..], [("expiredAt", Shown::Inspected(date))] if date == "2020-09-13T12:36:40.000Z")
        );
    }

    #[test]
    fn http_exceptions_print_their_options() {
        let keys = |thrown: Thrown| {
            let printed = thrown.printed().unwrap();
            let shown: Vec<String> = printed
                .entries
                .iter()
                .map(|(key, shown)| match shown {
                    Shown::Value(value) => format!(
                        "{key}={}",
                        crate::js::inspect::inspect(value).to_string_lossy()
                    ),
                    Shown::Inspected(text) => format!("{key}={text}"),
                })
                .collect();
            format!("{} | {}", printed.header, shown.join(" "))
        };
        assert_eq!(
            keys(Thrown::builtin(404, "Not Found", &[])),
            "NotFoundException: Not Found | response={ message: 'Not Found', statusCode: 404 } status=404 options={} cause=undefined errorCode=undefined"
        );
        let options = Value::object(vec![
            ("cause", Value::str("why")),
            ("errorCode", Value::str("E1")),
        ]);
        assert_eq!(
            keys(Thrown::builtin(
                403,
                "Forbidden",
                &[Value::str("no"), options]
            )),
            "ForbiddenException: no | response={ message: 'no', error: 'Forbidden', statusCode: 403, errorCode: 'E1' } status=403 options={ cause: 'why', errorCode: 'E1' } cause='why' errorCode='E1'"
        );
        assert_eq!(
            keys(Thrown::http_exception(Value::str("teapot"), 418, None)),
            "HttpException: teapot | response='teapot' status=418 options=undefined cause=undefined errorCode=undefined"
        );
    }

    #[test]
    fn http_exception_and_unknown_errors() {
        assert_eq!(
            Thrown::http_exception(Value::str("teapot"), 418, None).describe(),
            r#"418 {"statusCode":418,"message":"teapot"}"#
        );
        assert_eq!(
            Thrown::error("TypeError: x").describe(),
            r#"500 {"statusCode":500,"message":"Internal server error"}"#
        );
    }
}
