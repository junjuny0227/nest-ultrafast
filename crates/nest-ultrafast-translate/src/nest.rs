//! Nest semantics that do not depend on JavaScript evaluation.

use nest_ultrafast_runtime::di::Entry;

use crate::{
    ir::{Controller, HeaderDecorator, HttpMethod, Route},
    wiring::{Class, Wiring},
};

/// The success status Nest sets when the handler has no `@HttpCode()`:
/// 201 for `POST`, 200 for everything else.
pub fn default_status(method: HttpMethod) -> u16 {
    match method {
        HttpMethod::Post => 201,
        _ => 200,
    }
}

/// Joins `@Controller(path)` and `@Get(path)` the way Nest's route path factory does:
/// every part gets a leading slash, empty parts disappear, the result is never empty.
pub fn route_path(controller_path: Option<&str>, method_path: Option<&str>) -> String {
    let segments: Vec<&str> = [controller_path, method_path]
        .into_iter()
        .flatten()
        .flat_map(|part| part.split('/'))
        .filter(|segment| !segment.is_empty())
        .collect();
    format!("/{}", segments.join("/"))
}

/// The `res.setHeader()` calls Nest makes for a handler's `@Header()` decorators.
/// Decorators apply bottom-up, so Nest's metadata lists them bottom to top and the
/// topmost of two decorators for the same header is set last and wins.
pub fn response_headers(decorators: &[HeaderDecorator]) -> Vec<(String, String)> {
    decorators
        .iter()
        .rev()
        .map(|header| (header.name.clone(), header.value.clone()))
        .collect()
}

/// The built-in `HttpException` subclasses of `@nestjs/common` 12: status and default
/// description (the `error` field of the body).
pub fn builtin_exception(name: &str) -> Option<(u16, &'static str)> {
    Some(match name {
        "BadRequestException" => (400, "Bad Request"),
        "UnauthorizedException" => (401, "Unauthorized"),
        "ForbiddenException" => (403, "Forbidden"),
        "NotFoundException" => (404, "Not Found"),
        "MethodNotAllowedException" => (405, "Method Not Allowed"),
        "NotAcceptableException" => (406, "Not Acceptable"),
        "RequestTimeoutException" => (408, "Request Timeout"),
        "ConflictException" => (409, "Conflict"),
        "GoneException" => (410, "Gone"),
        "PreconditionFailedException" => (412, "Precondition Failed"),
        "PayloadTooLargeException" => (413, "Payload Too Large"),
        "UnsupportedMediaTypeException" => (415, "Unsupported Media Type"),
        "ImATeapotException" => (418, "I'm a teapot"),
        "MisdirectedException" => (421, "Misdirected"),
        "UnprocessableEntityException" => (422, "Unprocessable Entity"),
        "InternalServerErrorException" => (500, "Internal Server Error"),
        "NotImplementedException" => (501, "Not Implemented"),
        "BadGatewayException" => (502, "Bad Gateway"),
        "ServiceUnavailableException" => (503, "Service Unavailable"),
        "GatewayTimeoutException" => (504, "Gateway Timeout"),
        "HttpVersionNotSupportedException" => (505, "HTTP Version Not Supported"),
        _ => return None,
    })
}

/// A route in the order Nest registers it with Express.
pub struct MappedRoute<'a> {
    /// The module (index) whose controller instance handles the route.
    pub module: usize,
    /// The controller's class index in [`Wiring::classes`].
    pub class: usize,
    pub controller: &'a Controller,
    pub route: &'a Route,
    pub path: String,
    pub status: u16,
    pub headers: Vec<(String, String)>,
}

/// Nest registers module by module in container order (`module_order`, from the
/// container's plan), controller by controller (`controllers` array order, each class
/// once), method by method (declaration order). Express then uses the first match, so
/// this order is part of the observable behavior.
pub fn mapped_routes<'a>(wiring: &Wiring<'a>, module_order: &[usize]) -> Vec<MappedRoute<'a>> {
    let mut mapped = Vec::new();
    for &module in module_order {
        let mut seen = Vec::new();
        for entry in &wiring.graph.modules[module].controllers {
            let Entry::Defined(class) = *entry else {
                continue;
            };
            if seen.contains(&class) {
                continue;
            }
            seen.push(class);
            let Class::Controller(controller) = wiring.classes[class] else {
                continue;
            };
            for route in &controller.routes {
                mapped.push(MappedRoute {
                    module,
                    class,
                    controller,
                    route,
                    path: route_path(controller.path.as_deref(), route.path.as_deref()),
                    status: route
                        .http_code
                        .unwrap_or_else(|| default_status(route.http_method)),
                    headers: response_headers(&route.headers),
                });
            }
        }
    }
    mapped
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joins_paths_like_nest() {
        assert_eq!(route_path(None, None), "/");
        assert_eq!(route_path(Some(""), Some("")), "/");
        assert_eq!(route_path(Some("cats"), None), "/cats");
        assert_eq!(route_path(Some("/cats/"), Some("/count/")), "/cats/count");
        assert_eq!(route_path(None, Some("info")), "/info");
        assert_eq!(route_path(Some("api/v1"), Some("cats")), "/api/v1/cats");
        assert_eq!(
            route_path(Some("users/:id"), Some(":postId/")),
            "/users/:id/:postId"
        );
    }

    #[test]
    fn post_defaults_to_201() {
        assert_eq!(default_status(HttpMethod::Post), 201);
        assert_eq!(default_status(HttpMethod::Get), 200);
        assert_eq!(default_status(HttpMethod::Delete), 200);
    }

    #[test]
    fn topmost_header_decorator_is_set_last() {
        let header = |name: &str, value: &str| HeaderDecorator {
            name: name.into(),
            value: value.into(),
        };
        assert_eq!(
            response_headers(&[
                header("X-A", "top"),
                header("X-A", "bottom"),
                header("X-B", "b")
            ]),
            vec![
                ("X-B".to_owned(), "b".to_owned()),
                ("X-A".to_owned(), "bottom".to_owned()),
                ("X-A".to_owned(), "top".to_owned()),
            ]
        );
    }

    #[test]
    fn exception_table() {
        assert_eq!(
            builtin_exception("NotFoundException"),
            Some((404, "Not Found"))
        );
        assert_eq!(
            builtin_exception("ImATeapotException"),
            Some((418, "I'm a teapot"))
        );
        assert_eq!(builtin_exception("HttpException"), None);
    }
}
