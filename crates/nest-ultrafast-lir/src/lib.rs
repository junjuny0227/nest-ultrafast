//! The lowered program (LIR) of a NestJS application.
//!
//! The translator lowers the frontend's IR once, applying Nest's semantics (route paths,
//! registration order, the dependency injection graph, which methods are lifecycle
//! hooks, how a handler parameter is read) and turning every method body into
//! instructions for a small stack machine ([`Op`]). The engine runs a [`Program`]; the
//! native backend will print Rust from the same program, so both backends share one
//! lowering (see docs/architecture.md, "Engine mode").
//!
//! A program travels as JSON ([`encode`], [`decode`]) inside the application binary
//! ([`payload`]). [`LIR_VERSION`] changes with every incompatible change of these
//! types, and an engine refuses a program of another version.

use serde::{Deserialize, Serialize};

mod number;
pub mod payload;
mod verify;

pub use verify::verify;

/// The version of the types below. Bump it on every change an older engine could not
/// read (or would read differently).
pub const LIR_VERSION: u32 = 1;

/// An index into [`Program::functions`].
pub type FuncId = u32;

/// A whole application, ready to run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Program {
    /// [`LIR_VERSION`] of the translator that wrote it.
    pub lir_version: u32,
    pub bootstrap: Bootstrap,
    /// The modules, classes and providers, for the runtime's container.
    pub graph: Graph,
    /// The application's classes: class `i` of [`Graph::classes`] for every
    /// `i < classes.len()` (the graph lists only token classes after them).
    pub classes: Vec<Class>,
    pub functions: Vec<Function>,
    /// The arguments of dynamic modules (`X.forRoot(value)`): zero-parameter functions
    /// evaluated once at startup, in order; [`Op::LoadGlobal`] reads them.
    pub globals: Vec<FuncId>,
    /// `useValue` providers by [`Provide::Value`] index: zero-parameter functions.
    pub values: Vec<FuncId>,
    /// `useFactory` functions by [`Provide::Factory`] index.
    pub factories: Vec<FuncId>,
    /// Classes used as the type of a handler parameter (`metadata.metatype`).
    pub dtos: Vec<Dto>,
    /// In Nest's registration order: Express uses the first match.
    pub routes: Vec<Route>,
}

/// What `bootstrap()` does around `NestFactory.create()` and `app.listen()`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Bootstrap {
    pub port: Port,
    /// `app.setGlobalPrefix()`, when it mounts anything.
    pub global_prefix: Option<GlobalPrefix>,
    /// `app.enableShutdownHooks()`: the signals as Nest registers them.
    pub shutdown_signals: Option<Vec<String>>,
    /// The statements after `await app.listen()`: a function of one parameter, the URL
    /// `app.getUrl()` resolves to.
    pub after_listen: Option<FuncId>,
}

/// The port given to `app.listen()`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Port {
    /// `app.listen(3000)`
    Fixed { value: u16 },
    /// `process.env.NAME ?? 3000` (`emptyFallsBack`: `||`).
    #[serde(rename_all = "camelCase")]
    Env {
        name: String,
        default: u16,
        empty_falls_back: bool,
    },
}

/// `app.setGlobalPrefix(prefix, { exclude })`: the normalized prefix, and where Nest
/// mounts its not-found handler for each excluded route. Route paths already carry it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GlobalPrefix {
    pub prefix: String,
    pub excluded: Vec<String>,
}

/// Where something came from in the application's sources.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Source {
    pub file: String,
    pub line: u32,
    pub column: u32,
}

/// The runtime container's graph (`di::Graph`), as data. `None` is an `undefined` entry.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Graph {
    pub classes: Vec<ClassDef>,
    pub modules: Vec<ModuleDef>,
    /// The descriptions of the symbol tokens.
    pub symbols: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ClassDef {
    pub name: String,
    pub deps: Vec<Dep>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Dep {
    pub token: Token,
    pub optional: bool,
    /// The property of a property dependency.
    pub key: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Token {
    Class { index: u32 },
    Name { value: String },
    Symbol { index: u32 },
    Undefined,
    Global { name: String },
    Builtin { name: String },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ModuleDef {
    pub name: String,
    pub metatype: String,
    pub global: bool,
    pub imports: Vec<Option<u32>>,
    pub dynamic_imports: u32,
    pub providers: Vec<Option<ProviderDef>>,
    pub controllers: Vec<Option<u32>>,
    pub exports: Vec<Option<Export>>,
    pub injectables: Vec<u32>,
    pub enhancers: Vec<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProviderDef {
    pub token: Token,
    pub provide: Provide,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Provide {
    Class { class: u32 },
    Value { value: u32 },
    Factory { factory: u32, inject: Vec<Dep> },
    Existing { token: Token },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Export {
    Token { token: Token },
    Module { module: u32 },
}

/// A provider or controller class of the application. An instance holds its injected
/// dependencies (by dependency index) and its fields.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Class {
    pub name: String,
    pub source: Source,
    /// In the order the constructor sets them: injected values first, then the class
    /// fields with their initializers.
    pub fields: Vec<Field>,
    /// The lifecycle hooks the container calls.
    pub hooks: Vec<HookRef>,
    /// The methods others can call by name (`this.dep.method()` through a token whose
    /// provider may be another class); `None` when nothing calls this class by name.
    pub dispatch: Option<Vec<MethodRef>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Field {
    pub name: String,
    pub init: FieldInit,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum FieldInit {
    Undefined,
    /// The value injected as dependency `index` (`useValue`, `useFactory`).
    Dep {
        index: u32,
    },
    /// A field initializer: a zero-parameter function.
    Value {
        function: FuncId,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Hook {
    OnModuleInit,
    OnApplicationBootstrap,
    OnModuleDestroy,
    /// Gets the signal as its first argument.
    BeforeApplicationShutdown,
    /// Gets the signal as its first argument.
    OnApplicationShutdown,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HookRef {
    pub hook: Hook,
    pub function: FuncId,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MethodRef {
    pub name: String,
    pub function: FuncId,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum HttpMethod {
    Get,
    Post,
    Put,
    Patch,
    Delete,
}

/// One mapped route with everything Nest runs around its handler.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Route {
    pub method: HttpMethod,
    /// The full, normalized path.
    pub path: String,
    /// The success status.
    pub status: u16,
    /// `res.setHeader()` calls, in the order Nest makes them.
    pub headers: Vec<Header>,
    /// The controller instance: its module and its class index.
    pub module: u32,
    pub class: u32,
    pub handler: FuncId,
    pub class_name: String,
    pub handler_name: String,
    pub class_metadata: Vec<Metadata>,
    pub handler_metadata: Vec<Metadata>,
    /// In the order of Nest's `ROUTE_ARGS_METADATA` keys: the last parameter first.
    pub params: Vec<Param>,
    pub arity: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Header {
    pub name: String,
    pub value: String,
}

/// `SetMetadata(key, value)`: the value is a zero-parameter function run at startup.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Metadata {
    pub key: String,
    pub value: FuncId,
}

/// A handler parameter: how Nest reads it, its `ArgumentMetadata` and its pipes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Param {
    /// The position in the handler's argument list.
    pub index: u32,
    pub extract: Extract,
    pub param_type: ParamType,
    pub data: Option<String>,
    pub metatype: Metatype,
    /// Global, controller and handler pipes, then the parameter's own.
    pub pipes: Vec<Enhancer>,
}

/// What Nest's route params factory reads for a parameter.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Extract {
    /// `req.params[name]`, or `req.params`.
    Param { name: Option<String> },
    /// `req.query[name]`, or `req.query`.
    Query { name: Option<String> },
    /// `req.body[name]`, or `req.body`.
    Body { name: Option<String> },
    /// `req.headers[name]` (`name` lower-cased).
    Header { name: String },
    /// `req.headers`
    Headers,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ParamType {
    Body,
    Query,
    Param,
    Headers,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Metatype {
    Undefined,
    Global { name: String },
    Dto { index: u32 },
}

/// A guard, interceptor or pipe. LIR 1 has the parse pipes only; the translator
/// rejects the others in engine mode (NU0011).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Enhancer {
    ParsePipe { pipe: ParsePipe },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ParsePipe {
    Int,
    Float,
    Bool,
}

/// A class with class-validator rules.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Dto {
    pub name: String,
    pub properties: Vec<DtoProperty>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DtoProperty {
    pub name: String,
    pub rules: Vec<Rule>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Rule {
    IsString,
    IsInt,
    IsNumber,
    IsBoolean,
    IsNotEmpty,
    IsOptional,
    Min { value: f64 },
    Max { value: f64 },
    Length { min: f64, max: Option<f64> },
}

/// A method, a handler, a factory, an initializer: code for the stack machine.
///
/// Slots `0..params` hold the arguments (missing ones are `undefined`, extra ones are
/// dropped); the other slots up to `locals` hold `const`s, `let`s, closure parameters
/// and temporaries, all `undefined` at the start.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Function {
    /// `Class.method`, for messages.
    pub name: String,
    pub source: Source,
    pub params: u32,
    pub locals: u32,
    /// Returns a promise at once and runs up to its first `await`.
    #[serde(rename = "async")]
    pub is_async: bool,
    /// The class whose instance is `this`, if any.
    pub class: Option<u32>,
    pub code: Vec<Op>,
    /// Arrow functions of the body ([`Op::Iterate`], [`Op::CallClosure`]).
    pub closures: Vec<Closure>,
}

/// An arrow function. It runs on its function's slots (a JavaScript closure sees the
/// enclosing variables themselves, not copies) and never outlives the call that runs
/// it, so it needs no environment of its own. Its own parameters are slots too.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Closure {
    pub params: Vec<u32>,
    pub code: Vec<Op>,
}

/// One instruction. Operands are taken from the top of the operand stack (the last
/// pushed is the last operand) and the result is pushed.
///
/// Control flow is structured, as in WebAssembly: [`Op::If`] and the short-circuit
/// operators carry their blocks instead of jumping to offsets, so the program has no
/// unstructured jumps and a backend that prints source (the native one) can turn every
/// block back into an `if`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase", deny_unknown_fields)]
pub enum Op {
    Undefined,
    Null,
    Bool {
        value: bool,
    },
    Number {
        #[serde(with = "number")]
        value: f64,
    },
    String {
        value: String,
    },
    /// Pushes slot `slot`.
    Load {
        slot: u32,
    },
    /// Pops into slot `slot`.
    Store {
        slot: u32,
    },
    /// Pushes [`Program::globals`]`[index]`'s value.
    LoadGlobal {
        index: u32,
    },
    /// `this.field`
    GetField {
        field: u32,
    },
    /// `this.field = value`: pops the value.
    SetField {
        field: u32,
    },
    Dup,
    Pop,
    /// `object.key`: pops the object.
    Get {
        key: String,
    },
    /// `object.key = value`: pops the value, then the object.
    Set {
        key: String,
    },
    Binary {
        operator: BinaryOp,
    },
    /// `!value`
    Not,
    /// `-value`
    Negate,
    /// `+value`
    ToNumber,
    /// A template literal: pops `quasis.len() - 1` values.
    Template {
        quasis: Vec<String>,
    },
    /// An array literal of the last `count` values.
    Array {
        count: u32,
    },
    /// An object literal: one value per entry, in order.
    Object {
        entries: Vec<ObjectEntry>,
    },
    /// A global function with the `argc` values it reads.
    CallGlobal {
        function: GlobalFunction,
        argc: u32,
    },
    /// A method of the application, by function: `argc` arguments (padded with
    /// `undefined` or cut to the function's `params`).
    Call {
        function: FuncId,
        receiver: Receiver,
        argc: u32,
    },
    /// `this.dep.method(args)` by name, whatever the dependency turned out to be.
    /// `callee` is the source text, for V8's message.
    CallByName {
        dep: u32,
        method: String,
        callee: String,
        argc: u32,
    },
    /// Reads `array.method` before the arguments run: `null` and `undefined` throw.
    /// Leaves the array.
    MethodOf {
        method: String,
    },
    /// `array.push(args)`: pops the arguments and the array.
    Push {
        callee: String,
        argc: u32,
    },
    /// `array.find(callback)` and the like, with closure `closure` as the callback:
    /// pops the array.
    Iterate {
        method: ArrayMethod,
        callee: String,
        closure: u32,
    },
    /// Calls closure `closure` with `argc` arguments.
    CallClosure {
        closure: u32,
        argc: u32,
    },
    /// `x++`, `--x`: pops a value, pushes the result of the expression and then the
    /// new value (to be stored).
    Update {
        #[serde(with = "number")]
        delta: f64,
        prefix: bool,
    },
    /// Pops the condition and runs one block.
    If {
        then: Vec<Op>,
        otherwise: Vec<Op>,
    },
    /// `left && right`: with `left` on the stack, runs `right` (which pushes the result
    /// instead of `left`) only when `left` is truthy.
    And {
        right: Vec<Op>,
    },
    /// `left || right`
    Or {
        right: Vec<Op>,
    },
    /// `left ?? right`
    Nullish {
        right: Vec<Op>,
    },
    /// `await value`
    Await,
    /// Pops the result and returns it.
    Return,
    /// An error JavaScript itself throws here: `name: message`.
    ThrowError {
        message: String,
    },
    /// `throw new XException(args)` of `@nestjs/common`: pops `argc` arguments.
    ThrowBuiltin {
        status: u16,
        description: String,
        argc: u32,
    },
    /// `throw new HttpException(response, status, options)`: pops the response and,
    /// with `options`, the options.
    ThrowHttp {
        status: u16,
        options: bool,
    },
    /// `new Promise((resolve) => setTimeout(resolve, ms))`
    Delay,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BinaryOp {
    Add,
    Subtract,
    Multiply,
    Divide,
    Remainder,
    StrictEquals,
    StrictNotEquals,
    Less,
    LessOrEqual,
    Greater,
    GreaterOrEqual,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum ObjectEntry {
    Property { key: String },
    Spread,
}

/// A global function. Each reads exactly the arguments the lowering pushed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "name", rename_all = "camelCase", deny_unknown_fields)]
pub enum GlobalFunction {
    String,
    Number,
    JsonStringify,
    PromiseResolve,
    PromiseAll,
    ConsoleLog,
    ConsoleError,
    DateNow,
    #[serde(rename_all = "camelCase")]
    ParseInt {
        radix_ten: bool,
    },
    IsNaN,
    RandomUuid,
    ObjectAssign,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Receiver {
    This,
    Dep { index: u32 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ArrayMethod {
    Find,
    FindIndex,
    Filter,
    Map,
    Some,
}

/// The program as the bytes of a payload.
pub fn encode(program: &Program) -> Vec<u8> {
    serde_json::to_vec(program).expect("a program always serializes")
}

/// Why a payload cannot be read as a program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecodeError {
    /// Written for another [`LIR_VERSION`].
    Version { found: u32 },
    /// Not a program of this version.
    Invalid(String),
}

impl std::fmt::Display for DecodeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DecodeError::Version { found } => write!(
                f,
                "the application was built for LIR version {found}, but this engine runs version {LIR_VERSION}; build it again with the nest-ultrafast that matches this engine"
            ),
            DecodeError::Invalid(reason) => {
                write!(f, "the application's program is invalid: {reason}")
            }
        }
    }
}

/// Reads a program: its version first, so that another version is reported as such
/// rather than as whatever field it changed.
pub fn decode(bytes: &[u8]) -> Result<Program, DecodeError> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Version {
        lir_version: u32,
    }
    let version: Version =
        serde_json::from_slice(bytes).map_err(|error| DecodeError::Invalid(error.to_string()))?;
    if version.lir_version != LIR_VERSION {
        return Err(DecodeError::Version {
            found: version.lir_version,
        });
    }
    let program: Program =
        serde_json::from_slice(bytes).map_err(|error| DecodeError::Invalid(error.to_string()))?;
    verify(&program).map_err(DecodeError::Invalid)?;
    Ok(program)
}

#[cfg(test)]
mod tests;
