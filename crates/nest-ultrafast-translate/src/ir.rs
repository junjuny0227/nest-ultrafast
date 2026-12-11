//! The intermediate representation the frontend emits (JSON, camelCase).
//!
//! It records facts read from the TypeScript program (which classes, decorators, paths and
//! constant return values) and does not interpret Nest semantics; that happens in
//! [`crate::nest`]. Bump [`IR_VERSION`] on any breaking change, in both halves.

use serde::Deserialize;

pub const IR_VERSION: u32 = 1;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Program {
    pub ir_version: u32,
    pub bootstrap: Bootstrap,
    /// Reachable modules, root module first.
    pub modules: Vec<Module>,
    pub controllers: Vec<Controller>,
}

/// Where a construct came from, for comments in the generated code.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Source {
    /// Relative to the application root, `/`-separated.
    pub file: String,
    pub line: u32,
}

/// `NestFactory.create(RootModule)` followed by `app.listen(port)`.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Bootstrap {
    pub root_module: String,
    pub port: PortExpr,
    pub source: Source,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum PortExpr {
    /// `app.listen(3000)`
    Fixed { value: u16 },
    /// `app.listen(process.env.PORT ?? 3000)` or `|| 3000`
    Env {
        name: String,
        default: u16,
        fallback: Fallback,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Fallback {
    /// `??`
    Nullish,
    /// `||`
    Falsy,
}

/// A `@Module()` class.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Module {
    /// Unique among modules; the class name unless two classes share it.
    pub id: String,
    pub name: String,
    pub source: Source,
    /// Controller ids, in the order of the `controllers` array.
    pub controllers: Vec<String>,
}

/// A `@Controller()` class.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Controller {
    pub id: String,
    pub name: String,
    pub source: Source,
    /// The `@Controller('path')` argument, if any.
    pub path: Option<String>,
    /// Handlers in declaration order (Nest's scan order).
    pub routes: Vec<Route>,
}

/// A method decorated with `@Get()`, `@Post()`, ...
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Route {
    /// The TypeScript method name.
    pub handler: String,
    pub http_method: HttpMethod,
    /// The decorator's path argument, if any.
    pub path: Option<String>,
    pub source: Source,
    pub response: Response,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum HttpMethod {
    Get,
    Post,
    Put,
    Patch,
    Delete,
}

/// The handler's constant return value, already classified and stringified by the
/// frontend with JavaScript's own `String()` and `JSON.stringify`.
#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Response {
    /// A primitive: Nest replies `res.send(String(value))`.
    Text { value: String },
    /// An object or array: Nest replies `res.json(value)`.
    Json { value: String },
}
