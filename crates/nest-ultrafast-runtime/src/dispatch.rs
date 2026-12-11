//! Request dispatch: route lookup, handler call and reply, without any I/O.

use crate::{
    Reply, Route, exception,
    express::{self, APPLICATION_JSON, Outgoing, Payload, RequestHead, TEXT_HTML},
    router,
};

/// Handles one request the way the Nest application would.
pub(crate) fn dispatch(routes: &[Route], request: &RequestHead) -> Outgoing {
    let path = request.path();
    let matched = routes.iter().find(|route| {
        route.method.handles(&request.method) && router::matches_literal(&route.path, path)
    });
    match matched {
        Some(route) => express::send(request, route.status, payload((route.handler)())),
        // Nest registers a final handler that throws
        // `new NotFoundException(`Cannot ${method} ${originalUrl}`)`.
        None => express::send(
            request,
            404,
            exception::not_found(&format!(
                "Cannot {} {}",
                request.method, request.original_url
            )),
        ),
    }
}

fn payload(reply: Reply) -> Payload {
    match reply {
        Reply::Text(text) => Payload {
            content_type: TEXT_HTML,
            body: text.into_bytes(),
        },
        Reply::Json(json) => Payload {
            content_type: APPLICATION_JSON,
            body: json.into_bytes(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::dispatch;
    use crate::{Method, Reply, Route, express::RequestHead};

    fn routes() -> Vec<Route> {
        vec![
            Route::new(Method::Get, "/", 200, || Reply::text("Hello World!")),
            Route::new(Method::Post, "/items", 201, || Reply::text("created")),
            Route::new(Method::Get, "/cats", 200, || Reply::json(r#"["Tom"]"#)),
        ]
    }

    fn request(method: &str, url: &str) -> RequestHead {
        RequestHead {
            method: method.into(),
            original_url: url.into(),
            headers: Vec::new(),
        }
    }

    #[test]
    fn routes_by_method_and_path_ignoring_query() {
        let out = dispatch(&routes(), &request("GET", "/?x=1"));
        assert_eq!(
            (out.status, out.body.as_slice()),
            (200, b"Hello World!".as_slice())
        );
        assert_eq!(dispatch(&routes(), &request("POST", "/items")).status, 201);
        assert_eq!(
            dispatch(&routes(), &request("GET", "/cats")).header("content-type"),
            Some("application/json; charset=utf-8")
        );
    }

    #[test]
    fn head_uses_the_get_route() {
        let out = dispatch(&routes(), &request("HEAD", "/"));
        assert_eq!(out.status, 200);
        assert!(out.body.is_empty());
    }

    #[test]
    fn unmatched_is_nest_not_found_with_original_url() {
        let out = dispatch(&routes(), &request("POST", "/?x=1"));
        assert_eq!(out.status, 404);
        assert_eq!(
            String::from_utf8(out.body).unwrap(),
            r#"{"message":"Cannot POST /?x=1","error":"Not Found","statusCode":404}"#
        );
    }
}
