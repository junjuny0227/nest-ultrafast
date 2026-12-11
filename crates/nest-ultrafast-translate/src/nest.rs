//! Nest semantics that do not depend on JavaScript evaluation.

use crate::ir::{HttpMethod, Program};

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

/// A route in the order Nest registers it with Express.
pub struct MappedRoute<'a> {
    pub controller: &'a crate::ir::Controller,
    pub route: &'a crate::ir::Route,
    pub path: String,
    pub status: u16,
}

/// Nest registers module by module, controller by controller (array order), method by
/// method (declaration order). Express then uses the first match, so this order is part
/// of the observable behavior.
pub fn mapped_routes(program: &Program) -> Result<Vec<MappedRoute<'_>>, String> {
    let mut mapped = Vec::new();
    for module in &program.modules {
        for controller_id in &module.controllers {
            let controller = program
                .controllers
                .iter()
                .find(|controller| &controller.id == controller_id)
                .ok_or_else(|| {
                    format!(
                        "module {} lists unknown controller {controller_id}",
                        module.id
                    )
                })?;
            for route in &controller.routes {
                mapped.push(MappedRoute {
                    controller,
                    route,
                    path: route_path(controller.path.as_deref(), route.path.as_deref()),
                    status: default_status(route.http_method),
                });
            }
        }
    }
    Ok(mapped)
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
    }

    #[test]
    fn post_defaults_to_201() {
        assert_eq!(default_status(HttpMethod::Post), 201);
        assert_eq!(default_status(HttpMethod::Get), 200);
        assert_eq!(default_status(HttpMethod::Delete), 200);
    }
}
