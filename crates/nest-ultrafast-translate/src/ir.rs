//! The intermediate representation the frontend emits (JSON, camelCase).
//!
//! It records facts read from the TypeScript program (which classes, decorators, paths,
//! handler parameters and handler bodies) and does not interpret Nest semantics; that
//! happens in [`crate::nest`]. Bump [`IR_VERSION`] on any breaking change, in both halves.

use serde::Deserialize;

pub const IR_VERSION: u32 = 4;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Program {
    pub ir_version: u32,
    pub bootstrap: Bootstrap,
    /// Reachable modules, root module first.
    pub modules: Vec<Module>,
    pub controllers: Vec<Controller>,
    /// `@Injectable()` classes listed in some module's `providers`.
    pub providers: Vec<Provider>,
}

/// Where a construct came from, for comments in the generated code.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Source {
    /// Relative to the application root, `/`-separated.
    pub file: String,
    pub line: u32,
    /// 1-based, in UTF-16 code units (TypeScript's character offset).
    pub column: u32,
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
    /// Unique among all classes; the class name unless two classes share it.
    pub id: String,
    pub name: String,
    pub source: Source,
    /// Module ids, in the order of the `imports` array.
    pub imports: Vec<ModuleEntry>,
    /// Provider ids, in the order of the `providers` array.
    pub providers: Vec<ModuleEntry>,
    /// Controller ids, in the order of the `controllers` array.
    pub controllers: Vec<ModuleEntry>,
    /// Provider or module ids, in the order of the `exports` array.
    pub exports: Vec<ModuleEntry>,
}

/// One element of a `@Module()` array.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ModuleEntry {
    /// The class id, or `None` when the class is `undefined` while the decorator runs
    /// (its file has not finished loading: a circular import).
    pub class: Option<String>,
    /// The entry as written (the class name), for messages about classes that are not
    /// part of the program, such as an export that no module provides.
    pub name: String,
    pub source: Source,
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
    /// Constructor parameters, in order.
    pub deps: Vec<Dep>,
    /// Class fields, in declaration order.
    pub fields: Vec<Field>,
    /// Methods without a route decorator, in declaration order.
    pub methods: Vec<Method>,
    /// Handlers in declaration order (Nest's scan order).
    pub routes: Vec<Route>,
}

/// An `@Injectable()` class.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Provider {
    pub id: String,
    pub name: String,
    pub source: Source,
    pub deps: Vec<Dep>,
    pub fields: Vec<Field>,
    pub methods: Vec<Method>,
}

/// A constructor parameter property: `private readonly cats: CatsService`.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Dep {
    /// The property name.
    pub name: String,
    pub token: Token,
    pub source: Source,
}

/// What `design:paramtypes` holds for a constructor parameter.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Token {
    /// A class of the application. `name` is its name, for messages about classes the
    /// program does not otherwise read (provided by no module).
    Class { id: String, name: String },
    /// The class is `undefined` when the decorator runs (a circular import).
    Undefined,
    /// A global constructor TypeScript writes for a type that is not a class
    /// (`Object` for an interface, `String` for `string`, ...).
    Global { name: String },
}

/// A class field: `private cats: Cat[] = [];`
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Field {
    pub name: String,
    /// The initializer; `undefined` without one.
    pub value: Option<Expr>,
    pub source: Source,
}

/// A method without a route decorator (a helper, a service method, `onModuleInit`).
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Method {
    pub name: String,
    /// Parameter names.
    pub params: Vec<String>,
    /// Declared `async`: a call runs the body up to its first `await` and returns a
    /// promise.
    #[serde(rename = "async")]
    pub is_async: bool,
    pub body: Vec<Stmt>,
    pub source: Source,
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
    /// Declared `async`.
    #[serde(rename = "async")]
    pub is_async: bool,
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
    /// `let name = value;` or `let name;`
    Let { name: String, value: Option<Expr> },
    /// `value;` (a call, an assignment, `x++`, ...)
    Expression { value: Expr },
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
    /// A parameter, a `const` or a `let`.
    Local {
        name: String,
    },
    /// `this.name`, a class field.
    Field {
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
    /// A call of a global function: `String(x)`, `Promise.all(array)`, `console.log(...)`, ...
    Call {
        callee: Global,
        args: Vec<Expr>,
    },
    /// `this.method(args)` or `this.dependency.method(args)`. `class` is the id of the
    /// class that declares the method.
    MethodCall {
        receiver: Receiver,
        class: String,
        method: String,
        args: Vec<Expr>,
    },
    /// `object.push(...)`, `object.find(callback)`, ... on an array-typed `object`.
    /// `callee` is the source text of `object.method`, for V8's error message.
    ArrayCall {
        method: ArrayMethod,
        object: Box<Expr>,
        args: Vec<Expr>,
        callee: String,
    },
    /// An arrow function passed to an array method: `(item, index) => ...`. An
    /// expression body is a single `return`.
    Arrow {
        params: Vec<String>,
        body: Vec<Stmt>,
    },
    /// `target = value`, `target += value`, ...
    Assign {
        target: Target,
        op: AssignOp,
        value: Box<Expr>,
    },
    /// `target++`, `--target`, ...
    Update {
        target: Target,
        op: UpdateOp,
        prefix: bool,
    },
    /// `await value`, in an async method.
    Await {
        value: Box<Expr>,
    },
}

/// An entry of an object literal.
#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Property {
    /// `key: value` (or the shorthand `key`).
    Property { key: String, value: Expr },
    /// `...value`
    Spread { value: Expr },
}

/// Whose method a [`Expr::MethodCall`] calls.
#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Receiver {
    /// `this`
    This,
    /// `this.name`, an injected provider.
    Dependency { name: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ArrayMethod {
    Push,
    Find,
    FindIndex,
    Filter,
    Map,
}

/// What an assignment or update writes to.
#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Target {
    /// A parameter or a `let`.
    Local { name: String },
    /// `this.name`
    Field { name: String },
    /// `object.property` or `object['property']`
    Member { object: Box<Expr>, property: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum AssignOp {
    #[serde(rename = "=")]
    Assign,
    #[serde(rename = "+=")]
    Add,
    #[serde(rename = "-=")]
    Subtract,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum UpdateOp {
    #[serde(rename = "++")]
    Increment,
    #[serde(rename = "--")]
    Decrement,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum BinaryOp {
    #[serde(rename = "+")]
    Add,
    #[serde(rename = "===")]
    StrictEquals,
    #[serde(rename = "!==")]
    StrictNotEquals,
    #[serde(rename = "-")]
    Subtract,
    #[serde(rename = "*")]
    Multiply,
    #[serde(rename = "/")]
    Divide,
    #[serde(rename = "%")]
    Remainder,
    #[serde(rename = "<")]
    Less,
    #[serde(rename = "<=")]
    LessOrEqual,
    #[serde(rename = ">")]
    Greater,
    #[serde(rename = ">=")]
    GreaterOrEqual,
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
    #[serde(rename = "Promise.resolve")]
    PromiseResolve,
    #[serde(rename = "Promise.all")]
    PromiseAll,
    #[serde(rename = "console.log")]
    ConsoleLog,
    #[serde(rename = "console.info")]
    ConsoleInfo,
    #[serde(rename = "console.debug")]
    ConsoleDebug,
    #[serde(rename = "console.error")]
    ConsoleError,
    #[serde(rename = "console.warn")]
    ConsoleWarn,
}
