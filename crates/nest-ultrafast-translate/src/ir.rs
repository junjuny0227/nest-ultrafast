//! The intermediate representation the frontend emits (JSON, camelCase).
//!
//! It records facts read from the TypeScript program (which classes, decorators, paths,
//! handler parameters and handler bodies) and does not interpret Nest semantics; that
//! happens in [`crate::nest`]. Bump [`IR_VERSION`] on any breaking change, in both halves.

use serde::Deserialize;

pub const IR_VERSION: u32 = 2;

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
    /// The decorator's path argument, if any (literal segments and `:name` segments).
    pub path: Option<String>,
    pub source: Source,
    /// The `@HttpCode(n)` argument, if any.
    pub http_code: Option<u16>,
    /// `@Header(name, value)` decorators, top to bottom as written.
    pub headers: Vec<HeaderDecorator>,
    /// The handler's parameters, in order.
    pub params: Vec<Param>,
    /// The handler body.
    pub body: Vec<Stmt>,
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

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HeaderDecorator {
    pub name: String,
    pub value: String,
}

/// A handler parameter with its decorator: `@Param('id', ParseIntPipe) id: number`.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Param {
    /// The parameter's name in the handler body.
    pub name: String,
    pub decorator: ParamDecorator,
    /// The decorator's property name (`'id'`), if any.
    pub key: Option<String>,
    /// Pipes given to the decorator, in order.
    pub pipes: Vec<Pipe>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum ParamDecorator {
    Param,
    Query,
    Body,
    Headers,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum Pipe {
    ParseIntPipe,
    ParseFloatPipe,
    ParseBoolPipe,
}

/// A statement of the supported JavaScript subset.
#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Stmt {
    /// `const name = value;`
    Const { name: String, value: Expr },
    /// `return value;` or `return;`
    Return { value: Option<Expr> },
    /// `if (test) { then } else { otherwise }`
    If {
        test: Expr,
        then: Vec<Stmt>,
        otherwise: Vec<Stmt>,
    },
    /// `{ body }`
    Block { body: Vec<Stmt> },
    /// `throw new <exception>(args)` for an exception class of `@nestjs/common`.
    /// `status` is `HttpException`'s status argument, which must be a constant.
    Throw {
        exception: String,
        args: Vec<Expr>,
        status: Option<u16>,
    },
}

/// An expression of the supported JavaScript subset.
#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Expr {
    Undefined,
    Null,
    Bool {
        value: bool,
    },
    /// `String(value)` of the literal, as JavaScript prints it (`1e+21`, `Infinity`).
    Number {
        value: String,
    },
    String {
        value: String,
    },
    /// A handler parameter or a `const`.
    Local {
        name: String,
    },
    /// `object.property` or `object['property']`.
    Member {
        object: Box<Expr>,
        property: String,
    },
    /// `` `quasis[0]${values[0]}quasis[1]` ``
    Template {
        quasis: Vec<String>,
        values: Vec<Expr>,
    },
    Binary {
        op: BinaryOp,
        left: Box<Expr>,
        right: Box<Expr>,
    },
    Logical {
        op: LogicalOp,
        left: Box<Expr>,
        right: Box<Expr>,
    },
    Unary {
        op: UnaryOp,
        operand: Box<Expr>,
    },
    /// `test ? then : otherwise`
    Conditional {
        test: Box<Expr>,
        then: Box<Expr>,
        otherwise: Box<Expr>,
    },
    Array {
        items: Vec<Expr>,
    },
    Object {
        properties: Vec<Property>,
    },
    /// `String(x)`, `Number(x)` or `JSON.stringify(x)`.
    Call {
        callee: Global,
        args: Vec<Expr>,
    },
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Property {
    pub key: String,
    pub value: Expr,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum BinaryOp {
    #[serde(rename = "+")]
    Add,
    #[serde(rename = "===")]
    StrictEquals,
    #[serde(rename = "!==")]
    StrictNotEquals,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum LogicalOp {
    #[serde(rename = "&&")]
    And,
    #[serde(rename = "||")]
    Or,
    #[serde(rename = "??")]
    Nullish,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum UnaryOp {
    #[serde(rename = "!")]
    Not,
    #[serde(rename = "-")]
    Minus,
    #[serde(rename = "+")]
    Plus,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum Global {
    String,
    Number,
    #[serde(rename = "JSON.stringify")]
    JsonStringify,
}
