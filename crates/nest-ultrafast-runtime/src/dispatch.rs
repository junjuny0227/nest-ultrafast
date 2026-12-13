//! Request dispatch without any I/O: body parsers, route lookup, handler, reply.

use std::sync::Arc;

use crate::{
    Route,
    body::{self, Parsed},
    exception::Thrown,
    express::{self, APPLICATION_JSON, Outgoing, Payload, RequestHead, TEXT_HTML},
    js::{self, Value, json, number},
    middleware::{Error, Flow, Layer, Response, status_text},
    path_pattern::PathPattern,
    realm,
    request::Request,
    router::Match,
};

/// Who answers a request no route matched.
pub(crate) enum NotFound {
    /// Nest's not-found handler, for every path.
    Nest,
    /// Under `app.setGlobalPrefix()`: Nest's handler is mounted under the prefix
    /// (`app.use(prefix, router)` with `router.all('*path')`) and on each excluded
    /// route's path (`app.all(path)`); any other path falls through to Express's
    /// `finalhandler`.
    Prefixed {
        prefix: PathPattern,
        excluded: Vec<PathPattern>,
    },
}

/// Handles one request the way the Nest application on Express would: the body
/// parsers, the routes, the middleware that modules registered at `onModuleInit`
/// (`layers`), then Nest's not-found handler, or its error handler for an error passed
/// down the stack.
pub(crate) fn dispatch(
    routes: &[Route],
    layers: &[Box<dyn Layer>],
    not_found: &NotFound,
    request: &RequestHead,
    body: &[u8],
) -> Outgoing {
    // `app.use(json())` and `app.use(urlencoded())` run before any route.
    let content_length = request.header("content-length");
    let has_body = request.header("transfer-encoding").is_some()
        || content_length
            .as_ref()
            .is_some_and(|length| !number::from_js_string(length).is_nan());
    let parsed = body::parse(
        request.header("content-type").as_ref(),
        request.header("content-encoding").as_ref(),
        has_body,
        content_length.and_then(|length| length.to_string_lossy().trim().parse().ok()),
        body,
    );
    let mut pending = None;
    let body = match parsed {
        Parsed::Body(body) => body,
        Parsed::Failed(thrown) => {
            pending = Some(parser_error(thrown));
            Value::Undefined
        }
    };

    let path = request.path();
    // Express skips the routes while an error is pending.
    for route in routes.iter().filter(|_| pending.is_none()) {
        // Express matches (and decodes) a route's path before it looks at the method.
        let params = match route.pattern.matches(path) {
            Match::No => continue,
            Match::BadParam(raw) => {
                // `next(err)`: no later route matches with an error pending.
                pending = Some(Error::bad_param(&raw));
                break;
            }
            Match::Yes(params) => params,
        };
        if !route.method.handles(&request.method) {
            continue;
        }
        let input = Arc::new(Request::new(request.clone(), params, body));
        // From the guards to `res.json`, and through every microtask the handler
        // causes, Node runs the request without another request's code in between.
        let _realm = realm::enter();
        // Nest sets the status and the `@Header()` headers after the guards and
        // before the interceptors and pipes run, so they stay on an error reply from
        // a pipe or the handler (which only changes the status), not on one from a
        // guard.
        return match settle((route.handler)(&input)) {
            Ok(value) => reply(request, route.status, &route.headers, &value),
            Err(thrown) if input.has_route_headers() => {
                reply_thrown(request, &route.headers, &thrown)
            }
            Err(thrown) => reply_thrown(request, &[], &thrown),
        };
    }

    let mut response = Response::default();
    for layer in layers {
        let flow = match pending.take() {
            None => layer.handle(request, &mut response),
            Some(error) => layer.handle_error(error, request, &mut response),
        };
        match flow {
            Flow::Next => {}
            Flow::Error(error) => pending = Some(error),
            Flow::Done(outgoing) => return outgoing,
        }
    }
    if let Some(error) = pending {
        return nest_error_handler(request, &response, error);
    }

    if let NotFound::Prefixed { prefix, excluded } = not_found
        && !prefix.matches_start(path)
        && !excluded.iter().any(|route| route.matches(path))
    {
        return express::final_handler_not_found(request);
    }
    // Nest registers a final handler that throws
    // `new NotFoundException(`Cannot ${method} ${originalUrl}`)`.
    let message = format!("Cannot {} {}", request.method, request.original_url);
    reply_thrown(
        request,
        &[],
        &Thrown::builtin(404, "Not Found", &[Value::str(&message)]),
    )
}

/// A body parser's error as `next(err)` passes it: Nest maps it to `thrown`.
fn parser_error(thrown: Thrown) -> Error {
    match &thrown {
        Thrown::Http { body, .. } => {
            let message = match js::get(body, "message") {
                Ok(Value::String(message)) => message.to_string_lossy(),
                _ => String::new(),
            };
            Error::Mapped { message, thrown }
        }
        _ => Error::Thrown(thrown),
    }
}

/// Nest's error handler (`registerExceptionHandler`, mounted at the root): the error
/// goes through `ExpressAdapter.mapException`, then `BaseExceptionFilter`, whose reply
/// keeps the headers earlier middleware set (`send`'s `ETag`, `Content-Range`, ...).
fn nest_error_handler(request: &RequestHead, response: &Response, error: Error) -> Outgoing {
    let thrown = match error {
        Error::Thrown(thrown) | Error::Mapped { thrown, .. } => thrown,
        // `new HttpException(message, status)`; an error that must not reach the
        // client only gets the status text.
        Error::Http(error) if error.status < 500 => {
            let message = if error.expose {
                error.message.clone()
            } else {
                status_text(error.status)
                    .unwrap_or("Internal server error")
                    .to_owned()
            };
            Thrown::http_error(error.status, &message)
        }
        // A server fault stays unmapped: `handleUnknownError` answers its status and
        // status text, and logs it.
        Error::Http(error) => {
            eprintln!(
                "nest-ultrafast: ERROR [ExceptionsHandler] {}",
                error.message
            );
            let message = if error.expose {
                error.message.as_str()
            } else {
                status_text(error.status).unwrap_or("Internal server error")
            };
            Thrown::Http {
                status: error.status,
                body: Value::object(vec![
                    ("statusCode", Value::Number(f64::from(error.status))),
                    ("message", Value::str(message)),
                ]),
            }
        }
    };
    // `ExpressAdapter.reply` replaces a Content-Type that is not JSON, with a warning.
    let content_type = response
        .headers
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("content-type"));
    if let Some((_, content_type)) = content_type
        && !content_type.to_ascii_lowercase().contains("json")
    {
        eprintln!(
            "nest-ultrafast: WARN [ExpressAdapter] Content-Type doesn't match Reply body, you might need a custom ExceptionFilter for non-JSON responses"
        );
    }
    reply_thrown(request, &response.headers, &thrown)
}

/// `await` of what the handler returned (Nest awaits a promise), after the microtask
/// queue ran dry: nothing a translated handler does waits for I/O, so every promise it
/// returns is settled by then.
fn settle(outcome: Result<Value, Thrown>) -> Result<Value, Thrown> {
    js::run_microtasks();
    match outcome? {
        Value::Promise(promise) => promise.result().unwrap_or_else(|| {
            Err(Thrown::unsupported(
                "a handler whose promise never settles".to_owned(),
            ))
        }),
        value => Ok(value),
    }
}

/// `ExpressAdapter.reply(response, body, status)`
fn reply(
    request: &RequestHead,
    status: u16,
    headers: &[(String, String)],
    value: &Value,
) -> Outgoing {
    let payload = match value {
        Value::Undefined | Value::Null => None,
        Value::Array(_) | Value::Object(_) => match json::stringify(value) {
            Ok(body) => Some(Payload {
                content_type: APPLICATION_JSON.into(),
                body: body.expect("objects always serialize").to_utf8(),
            }),
            // `res.json()` throws (a value that contains itself); the exception filter
            // answers instead.
            Err(error) => return reply_thrown(request, headers, &Thrown::from(error)),
        },
        primitive => Some(Payload {
            content_type: TEXT_HTML.into(),
            body: primitive
                .to_js_string()
                .expect("primitives always convert to strings")
                .to_utf8(),
        }),
    };
    express::send(request, status, headers, payload)
}

/// `BaseExceptionFilter.catch(exception)`
fn reply_thrown(request: &RequestHead, headers: &[(String, String)], thrown: &Thrown) -> Outgoing {
    match thrown {
        Thrown::Http { .. } => {}
        Thrown::Error(message) => {
            eprintln!("nest-ultrafast: ERROR [ExceptionsHandler] {message}");
        }
        Thrown::Unsupported(what) => {
            eprintln!(
                "nest-ultrafast: answered {} {} with a 500: nest-ultrafast does not support {what} yet",
                request.method, request.original_url
            );
        }
    }
    let (status, body) = thrown.reply();
    reply(request, status, headers, &body)
}

#[cfg(test)]
mod tests {
    use super::{NotFound, dispatch};
    use crate::{
        Method, Outcome, Route, Thrown,
        express::RequestHead,
        js::{self, Value},
        pipes,
    };

    fn routes() -> Vec<Route> {
        vec![
            Route::new(Method::Get, "/", 200, |_| Ok(Value::str("Hello World!"))),
            Route::new(Method::Post, "/items", 201, |_| Ok(Value::str("created"))),
            Route::new(Method::Get, "/cats", 200, |_| {
                Ok(Value::array(vec![Value::str("Tom")]))
            }),
            Route::new(Method::Get, "/cats/:id", 200, |req| {
                pipes::parse_int(req.param("id"))
            })
            .header("X-Trace", "on"),
        ]
    }

    fn request(method: &str, url: &str) -> RequestHead {
        RequestHead {
            method: method.into(),
            original_url: url.into(),
            headers: Vec::new(),
        }
    }

    fn body(out: &crate::express::Outgoing) -> &str {
        std::str::from_utf8(&out.body).unwrap()
    }

    #[test]
    fn routes_by_method_and_path_ignoring_query() {
        let out = dispatch(
            &routes(),
            &[],
            &NotFound::Nest,
            &request("GET", "/?x=1"),
            b"",
        );
        assert_eq!((out.status, body(&out)), (200, "Hello World!"));
        assert_eq!(
            dispatch(
                &routes(),
                &[],
                &NotFound::Nest,
                &request("POST", "/items"),
                b""
            )
            .status,
            201
        );
        assert_eq!(
            dispatch(
                &routes(),
                &[],
                &NotFound::Nest,
                &request("GET", "/cats"),
                b""
            )
            .header("content-type"),
            Some("application/json; charset=utf-8")
        );
    }

    #[test]
    fn head_uses_the_get_route() {
        let out = dispatch(&routes(), &[], &NotFound::Nest, &request("HEAD", "/"), b"");
        assert_eq!(out.status, 200);
        assert!(out.body.is_empty());
    }

    #[test]
    fn unmatched_is_nest_not_found_with_original_url() {
        let out = dispatch(
            &routes(),
            &[],
            &NotFound::Nest,
            &request("POST", "/?x=1"),
            b"",
        );
        assert_eq!(out.status, 404);
        assert_eq!(
            body(&out),
            r#"{"message":"Cannot POST /?x=1","error":"Not Found","statusCode":404}"#
        );
    }

    #[test]
    fn pipe_errors_keep_route_headers() {
        let out = dispatch(
            &routes(),
            &[],
            &NotFound::Nest,
            &request("GET", "/cats/x"),
            b"",
        );
        assert_eq!(out.status, 400);
        assert_eq!(out.header("x-trace"), Some("on"));
        let out = dispatch(
            &routes(),
            &[],
            &NotFound::Nest,
            &request("GET", "/cats/7"),
            b"",
        );
        assert_eq!((out.status, body(&out)), (200, "7"));
    }

    #[test]
    fn handlers_run_one_at_a_time_like_node() {
        // A read-modify-write that yields in the middle: without the realm lock,
        // concurrent requests would lose updates that Node never loses.
        let counter = std::sync::Arc::new(crate::js::Shared::new(Value::Number(0.0)));
        let field = std::sync::Arc::clone(&counter);
        let routes = std::sync::Arc::new(vec![Route::new(Method::Post, "/inc", 201, move |_| {
            let old = field.borrow().clone();
            std::thread::yield_now();
            let new = crate::js::add(&old, &Value::Number(1.0))?;
            *field.borrow() = new.clone();
            Ok(new)
        })]);
        let threads: Vec<_> = (0..8)
            .map(|_| {
                let routes = std::sync::Arc::clone(&routes);
                std::thread::spawn(move || {
                    for _ in 0..500 {
                        assert_eq!(
                            dispatch(&routes, &[], &NotFound::Nest, &request("POST", "/inc"), b"")
                                .status,
                            201
                        );
                    }
                })
            })
            .collect();
        for thread in threads {
            thread.join().unwrap();
        }
        assert!(counter.borrow().strict_equals(&Value::Number(4000.0)));
    }

    /// `async inc() { const old = this.n; await null; await null; this.n = old + 1; return old; }`
    fn async_increment(counter: &std::sync::Arc<crate::js::Shared<Value>>) -> Outcome {
        let field = std::sync::Arc::clone(counter);
        Ok(js::async_fn(async move {
            let old = field.borrow().clone();
            js::await_value(Value::Null).await?;
            std::thread::yield_now();
            js::await_value(Value::Null).await?;
            *field.borrow() = js::add(&old, &Value::Number(1.0))?;
            Ok(old)
        }))
    }

    #[test]
    fn requests_do_not_interleave_at_awaits_like_node() {
        // Node runs a request's handler and all the microtasks it queues in one
        // event-loop callback, so another connection's request never runs between two
        // `await`s of settled promises: no update is lost (docs/architecture.md).
        let counter = std::sync::Arc::new(crate::js::Shared::new(Value::Number(0.0)));
        let field = std::sync::Arc::clone(&counter);
        let routes = std::sync::Arc::new(vec![Route::new(Method::Post, "/inc", 201, move |_| {
            async_increment(&field)
        })]);
        let threads: Vec<_> = (0..8)
            .map(|_| {
                let routes = std::sync::Arc::clone(&routes);
                std::thread::spawn(move || {
                    for _ in 0..300 {
                        assert_eq!(
                            dispatch(&routes, &[], &NotFound::Nest, &request("POST", "/inc"), b"")
                                .status,
                            201
                        );
                    }
                })
            })
            .collect();
        for thread in threads {
            thread.join().unwrap();
        }
        assert!(counter.borrow().strict_equals(&Value::Number(2400.0)));
    }

    #[test]
    fn a_promise_is_awaited_and_a_rejection_is_an_exception_reply() {
        let routes = vec![
            Route::new(Method::Get, "/ok", 200, |_| {
                Ok(js::async_fn(async {
                    let v = js::await_value(js::promise_resolve(Value::str("done"))).await?;
                    Ok(v)
                }))
            }),
            Route::new(Method::Get, "/gone", 200, |_| {
                Ok(js::async_fn(async {
                    js::await_value(Value::Null).await?;
                    Err(Thrown::builtin(404, "Not Found", &[Value::str("gone")]))
                }))
            })
            .header("X-Trace", "on"),
        ];
        let out = dispatch(&routes, &[], &NotFound::Nest, &request("GET", "/ok"), b"");
        assert_eq!((out.status, body(&out)), (200, "done"));
        let out = dispatch(&routes, &[], &NotFound::Nest, &request("GET", "/gone"), b"");
        assert_eq!(out.status, 404);
        assert_eq!(out.header("x-trace"), Some("on"));
        assert_eq!(
            body(&out),
            r#"{"message":"gone","error":"Not Found","statusCode":404}"#
        );
    }

    #[test]
    fn a_result_that_contains_itself_is_a_500() {
        let routes = vec![
            Route::new(Method::Get, "/cycle", 200, |_| {
                let list = Value::array(vec![]);
                crate::js::push(&list, "list.push", vec![list.clone()])?;
                Ok(list)
            })
            .header("X-Trace", "on"),
        ];
        let out = dispatch(
            &routes,
            &[],
            &NotFound::Nest,
            &request("GET", "/cycle"),
            b"",
        );
        assert_eq!(out.status, 500);
        assert_eq!(out.header("x-trace"), Some("on"));
        assert_eq!(
            body(&out),
            r#"{"statusCode":500,"message":"Internal server error"}"#
        );
    }

    #[test]
    fn bad_param_encoding_is_400_for_any_method() {
        let out = dispatch(
            &routes(),
            &[],
            &NotFound::Nest,
            &request("POST", "/cats/%FF"),
            b"",
        );
        assert_eq!(out.status, 400);
        assert_eq!(
            body(&out),
            r#"{"message":"Failed to decode param '%FF'","error":"Bad Request","statusCode":400}"#
        );
        assert_eq!(out.header("x-trace"), None);
    }
}
