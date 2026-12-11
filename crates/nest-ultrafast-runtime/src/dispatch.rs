//! Request dispatch without any I/O: body parsers, route lookup, handler, reply.

use crate::{
    Route,
    body::{self, Parsed},
    exception::Thrown,
    express::{self, APPLICATION_JSON, Outgoing, Payload, RequestHead, TEXT_HTML},
    js::{Value, json, number},
    request::Request,
    router::Match,
};

/// Handles one request the way the Nest application on Express would.
pub(crate) fn dispatch(routes: &[Route], request: &RequestHead, body: &[u8]) -> Outgoing {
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
    let body = match parsed {
        Parsed::Body(body) => body,
        Parsed::Failed(thrown) => return reply_thrown(request, &[], &thrown),
    };

    let path = request.path();
    for route in routes {
        // Express matches (and decodes) a route's path before it looks at the method.
        let params = match route.pattern.matches(path) {
            Match::No => continue,
            Match::BadParam(raw) => {
                let message = format!("Failed to decode param '{raw}'");
                return reply_thrown(
                    request,
                    &[],
                    &Thrown::bad_request_message(Value::str(&message)),
                );
            }
            Match::Yes(params) => params,
        };
        if !route.method.handles(&request.method) {
            continue;
        }
        let input = Request::new(request, params, body);
        // Nest sets the status and the `@Header()` headers before the pipes run, so
        // they stay on an error reply too (which only changes the status).
        return match (route.handler)(&input) {
            Ok(value) => reply(request, route.status, &route.headers, &value),
            Err(thrown) => reply_thrown(request, &route.headers, &thrown),
        };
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

/// `ExpressAdapter.reply(response, body, status)`
fn reply(
    request: &RequestHead,
    status: u16,
    headers: &[(String, String)],
    value: &Value,
) -> Outgoing {
    let payload = match value {
        Value::Undefined | Value::Null => None,
        Value::Array(_) | Value::Object(_) => Some(Payload {
            content_type: APPLICATION_JSON,
            body: json::stringify(value)
                .expect("objects always serialize")
                .to_utf8(),
        }),
        primitive => Some(Payload {
            content_type: TEXT_HTML,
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
    use super::dispatch;
    use crate::{Method, Route, express::RequestHead, js::Value, pipes};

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
        let out = dispatch(&routes(), &request("GET", "/?x=1"), b"");
        assert_eq!((out.status, body(&out)), (200, "Hello World!"));
        assert_eq!(
            dispatch(&routes(), &request("POST", "/items"), b"").status,
            201
        );
        assert_eq!(
            dispatch(&routes(), &request("GET", "/cats"), b"").header("content-type"),
            Some("application/json; charset=utf-8")
        );
    }

    #[test]
    fn head_uses_the_get_route() {
        let out = dispatch(&routes(), &request("HEAD", "/"), b"");
        assert_eq!(out.status, 200);
        assert!(out.body.is_empty());
    }

    #[test]
    fn unmatched_is_nest_not_found_with_original_url() {
        let out = dispatch(&routes(), &request("POST", "/?x=1"), b"");
        assert_eq!(out.status, 404);
        assert_eq!(
            body(&out),
            r#"{"message":"Cannot POST /?x=1","error":"Not Found","statusCode":404}"#
        );
    }

    #[test]
    fn pipe_errors_keep_route_headers() {
        let out = dispatch(&routes(), &request("GET", "/cats/x"), b"");
        assert_eq!(out.status, 400);
        assert_eq!(out.header("x-trace"), Some("on"));
        let out = dispatch(&routes(), &request("GET", "/cats/7"), b"");
        assert_eq!((out.status, body(&out)), (200, "7"));
    }

    #[test]
    fn bad_param_encoding_is_400_for_any_method() {
        let out = dispatch(&routes(), &request("POST", "/cats/%FF"), b"");
        assert_eq!(out.status, 400);
        assert_eq!(
            body(&out),
            r#"{"message":"Failed to decode param '%FF'","error":"Bad Request","statusCode":400}"#
        );
        assert_eq!(out.header("x-trace"), None);
    }
}
