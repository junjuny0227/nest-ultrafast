//! Nest semantics that do not depend on JavaScript evaluation.

use nest_ultrafast_runtime::{di::Entry, path_pattern::PathPattern};

use crate::{
    ir::{Controller, GlobalPrefix, HeaderDecorator, HttpMethod, MetaKey, Route},
    wiring::{Class, Wiring},
};

/// `Object.values(ShutdownSignal)` of `@nestjs/common` 12: what
/// `enableShutdownHooks()` listens to without arguments.
const DEFAULT_SHUTDOWN_SIGNALS: [&str; 11] = [
    "SIGHUP", "SIGINT", "SIGQUIT", "SIGILL", "SIGTRAP", "SIGABRT", "SIGBUS", "SIGFPE", "SIGSEGV",
    "SIGUSR2", "SIGTERM",
];

/// The signals of the `enableShutdownHooks()` calls, as Nest registers them: each
/// call's list (the default one if empty) upper-cased and trimmed, without duplicates
/// and without the signals an earlier call registered.
pub fn shutdown_signals(calls: &[Vec<String>]) -> Vec<String> {
    let mut active: Vec<String> = Vec::new();
    for call in calls {
        let names: Vec<String> = if call.is_empty() {
            DEFAULT_SHUTDOWN_SIGNALS
                .iter()
                .map(|&s| s.to_owned())
                .collect()
        } else {
            call.iter()
                .map(|s| s.to_uppercase().trim().to_owned())
                .collect()
        };
        for name in names {
            if !active.contains(&name) {
                active.push(name);
            }
        }
    }
    active
}

/// The runtime's key of a metadata entry: the string of `SetMetadata`, or a name of
/// its own for a decorator of `Reflector.createDecorator()` (whose key is random).
pub fn meta_key(key: &MetaKey) -> String {
    match key {
        MetaKey::String { value } => value.clone(),
        MetaKey::Decorator { id } => format!("\u{0}{id}"),
    }
}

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

/// Nest's `addLeadingSlash` (`@nestjs/common` utils): `''` stays empty.
fn add_leading_slash(path: &str) -> String {
    if path.is_empty() || path.starts_with('/') || path.starts_with("{/") {
        path.to_owned()
    } else {
        format!("/{path}")
    }
}

/// Nest's `stripEndSlash`: one trailing `/` removed.
fn strip_end_slash(path: &str) -> &str {
    path.strip_suffix('/').unwrap_or(path)
}

/// `ExpressAdapter.normalizePrefix`: `stripEndSlash(addLeadingSlash(prefix))`.
pub fn normalize_prefix(prefix: &str) -> String {
    strip_end_slash(&add_leading_slash(prefix)).to_owned()
}

/// The path `RoutePathFactory.create` tests against the global prefix's exclusions:
/// the controller's and the method's paths (each `/` by default, with a leading slash)
/// concatenated with `stripEndSlash(a) + addLeadingSlash(b)`.
fn unprefixed_path(controller_path: Option<&str>, method_path: Option<&str>) -> String {
    let mut path = String::new();
    for part in [controller_path.unwrap_or("/"), method_path.unwrap_or("/")] {
        let part = add_leading_slash(part);
        if !part.is_empty() {
            path = format!("{}{part}", strip_end_slash(&path));
        }
    }
    path
}

/// The path a route is served at under `app.setGlobalPrefix()`: the prefix (Nest's
/// `addLeadingSlash(prefix)`, without its trailing slash) before the joined path,
/// unless an `exclude` entry matches the route (path and method), as
/// `RoutePathFactory.create` does; then a leading slash and no trailing one.
pub fn prefixed_path(
    prefix: &GlobalPrefix,
    controller_path: Option<&str>,
    method_path: Option<&str>,
    method: HttpMethod,
) -> String {
    let joined = route_path(controller_path, method_path);
    let base = add_leading_slash(&prefix.prefix);
    if base.is_empty() {
        return joined;
    }
    let tested = add_leading_slash(&unprefixed_path(controller_path, method_path));
    let excluded = prefix.exclude.iter().any(|route| {
        let method_matches = match route.method.as_deref() {
            Some("ALL") => true,
            Some(name) => name == request_method(method),
            None => false,
        };
        method_matches
            && PathPattern::parse(&route.path).is_ok_and(|pattern| pattern.matches(&tested))
    });
    if excluded {
        return joined;
    }
    let path = format!("{}{joined}", strip_end_slash(&base));
    let path = add_leading_slash(if path.is_empty() { "/" } else { &path });
    if path == "/" {
        path
    } else {
        strip_end_slash(&path).to_owned()
    }
}

/// The `RequestMethod` member of a route's method.
fn request_method(method: HttpMethod) -> &'static str {
    match method {
        HttpMethod::Get => "GET",
        HttpMethod::Post => "POST",
        HttpMethod::Put => "PUT",
        HttpMethod::Patch => "PATCH",
        HttpMethod::Delete => "DELETE",
    }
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

/// `HttpErrorByCode[status]` of `@nestjs/common` 12, the exception class a parse pipe
/// throws for `errorHttpStatusCode`: every built-in subclass, by its status. Its
/// status and default description.
pub fn http_error_by_code(status: u16) -> Option<(u16, &'static str)> {
    [
        "BadGatewayException",
        "BadRequestException",
        "ConflictException",
        "ForbiddenException",
        "GatewayTimeoutException",
        "GoneException",
        "HttpVersionNotSupportedException",
        "ImATeapotException",
        "InternalServerErrorException",
        "MethodNotAllowedException",
        "MisdirectedException",
        "NotAcceptableException",
        "NotFoundException",
        "NotImplementedException",
        "PayloadTooLargeException",
        "PreconditionFailedException",
        "RequestTimeoutException",
        "ServiceUnavailableException",
        "UnauthorizedException",
        "UnprocessableEntityException",
        "UnsupportedMediaTypeException",
    ]
    .into_iter()
    .filter_map(builtin_exception)
    .find(|(s, _)| *s == status)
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
pub fn mapped_routes<'a>(
    wiring: &Wiring<'a>,
    module_order: &[usize],
    prefix: Option<&GlobalPrefix>,
) -> Vec<MappedRoute<'a>> {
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
                    path: match prefix {
                        Some(prefix) => prefixed_path(
                            prefix,
                            controller.path.as_deref(),
                            route.path.as_deref(),
                            route.http_method,
                        ),
                        None => route_path(controller.path.as_deref(), route.path.as_deref()),
                    },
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

/// The lines `RoutesResolver` and `RouterExplorer` write when `init()` mounts the routes
/// (context, message): per module in the container's order, per controller, `X
/// {/path}:` (the global prefix applies; no exclusion: Nest tests none without a
/// method), then `Mapped {/path, GET} route` per route, with the path it is mounted at.
pub fn route_lines(
    wiring: &Wiring<'_>,
    module_order: &[usize],
    prefix: Option<&GlobalPrefix>,
) -> Vec<(String, String)> {
    let mut lines = Vec::new();
    let mut current = None;
    for route in mapped_routes(wiring, module_order, prefix) {
        if current != Some((route.module, route.class)) {
            current = Some((route.module, route.class));
            lines.push(controller_line(route.controller, prefix));
        }
        lines.push((
            "RouterExplorer".to_owned(),
            format!(
                "Mapped {{{}, {}}} route",
                route.path,
                request_method(route.route.http_method)
            ),
        ));
    }
    // Controllers without routes have their line too, at their place.
    let mut out = Vec::new();
    let mut lines = lines.into_iter().peekable();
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
            if controller.routes.is_empty() {
                out.push(controller_line(controller, prefix));
                continue;
            }
            out.extend(lines.next());
            for _ in &controller.routes {
                out.extend(lines.next());
            }
        }
    }
    out
}

/// `RoutesResolver`'s line of a controller.
fn controller_line(controller: &Controller, prefix: Option<&GlobalPrefix>) -> (String, String) {
    let joined = route_path(controller.path.as_deref(), None);
    let path = match prefix.map(|p| add_leading_slash(&p.prefix)) {
        Some(base) if !base.is_empty() => {
            let path = format!("{}{joined}", strip_end_slash(&base));
            let path = add_leading_slash(if path.is_empty() { "/" } else { &path });
            if path == "/" {
                path
            } else {
                strip_end_slash(&path).to_owned()
            }
        }
        _ => joined,
    };
    (
        "RoutesResolver".to_owned(),
        format!("{} {{{path}}}:", controller.name),
    )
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

    fn prefix(prefix: &str, exclude: Vec<(&str, Option<&str>)>) -> GlobalPrefix {
        GlobalPrefix {
            prefix: prefix.into(),
            exclude: exclude
                .into_iter()
                .map(|(path, method)| crate::ir::ExcludedRoute {
                    path: path.into(),
                    mount: path.into(),
                    method: method.map(Into::into),
                })
                .collect(),
        }
    }

    #[test]
    fn global_prefix_joins_like_nest() {
        let api = prefix("api", vec![]);
        let get = HttpMethod::Get;
        assert_eq!(prefixed_path(&api, None, None, get), "/api");
        assert_eq!(prefixed_path(&api, Some("cats"), None, get), "/api/cats");
        assert_eq!(
            prefixed_path(&api, Some("/cats/"), Some(":id/"), get),
            "/api/cats/:id"
        );
        assert_eq!(
            prefixed_path(&prefix("/api/v1/", vec![]), Some("cats"), None, get),
            "/api/v1/cats"
        );
        assert_eq!(
            prefixed_path(&prefix("", vec![]), Some("cats"), None, get),
            "/cats"
        );
        assert_eq!(prefixed_path(&prefix("/", vec![]), None, None, get), "/");
        assert_eq!(
            prefixed_path(&prefix("/", vec![]), Some("cats"), None, get),
            "/cats"
        );
    }

    #[test]
    fn excluded_routes_keep_their_path() {
        let p = prefix(
            "api",
            vec![
                ("/health", Some("ALL")),
                ("/cats/:id", Some("GET")),
                ("/none", None),
            ],
        );
        let get = HttpMethod::Get;
        assert_eq!(prefixed_path(&p, Some("health"), None, get), "/health");
        assert_eq!(
            prefixed_path(&p, Some("HEALTH"), None, HttpMethod::Post),
            "/HEALTH"
        );
        assert_eq!(
            prefixed_path(&p, Some("health"), Some("deep"), get),
            "/api/health/deep"
        );
        assert_eq!(
            prefixed_path(&p, Some("cats"), Some(":id"), get),
            "/cats/:id"
        );
        assert_eq!(
            prefixed_path(&p, Some("cats"), Some(":id"), HttpMethod::Delete),
            "/api/cats/:id"
        );
        // A route object without a method matches nothing in Nest.
        assert_eq!(prefixed_path(&p, Some("none"), None, get), "/api/none");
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
