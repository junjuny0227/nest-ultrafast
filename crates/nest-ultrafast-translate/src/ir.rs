//! The intermediate representation the frontend emits (JSON, camelCase).
//!
//! It records facts read from the TypeScript program (which classes, decorators, paths,
//! handler parameters and handler bodies) and does not interpret Nest semantics; that
//! happens in [`crate::nest`]. Bump [`IR_VERSION`] on any breaking change, in both halves.

use serde::Deserialize;

pub const IR_VERSION: u32 = 40;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Program {
    pub ir_version: u32,
    pub bootstrap: Bootstrap,
    /// Reachable modules, root module first.
    pub modules: Vec<Module>,
    pub controllers: Vec<Controller>,
    /// `@Injectable()` classes listed in some module's `providers`, or used as a
    /// guard, interceptor or pipe.
    pub providers: Vec<Provider>,
    /// Classes used as the type of a handler parameter, with their class-validator
    /// decorators.
    pub dtos: Vec<Dto>,
    /// Classes that translated code creates with `new`.
    pub entities: Vec<Entity>,
    /// The module-level values translated code reads (M10), in the order Node evaluates
    /// them while the application's files load.
    #[serde(default)]
    pub scope: Vec<ScopeValue>,
    /// The top-level functions translated code calls (M10).
    #[serde(default)]
    pub functions: Vec<Helper>,
    /// The zod and valibot schemas of `schema` options (M21), read from their
    /// top-level initializers; [`Param::schema`], [`Route::serialize_schema`],
    /// [`Controller::serialize_schema`] and [`Enhancer::StandardSchemaSerializer`] refer
    /// to them by index.
    #[serde(default)]
    pub schemas: Vec<SchemaDef>,
    /// The installed packages of the gateways (M24), if there are any.
    #[serde(default)]
    pub gateway_releases: Option<nest_ultrafast_lir::GatewayReleases>,
}

/// A schema `const` (M21).
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SchemaDef {
    pub name: String,
    pub source: Source,
    pub tree: SchemaTree,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "package", rename_all = "camelCase", deny_unknown_fields)]
pub enum SchemaTree {
    Zod { root: nest_ultrafast_lir::ZodSchema },
    Valibot { root: ValibotSchema },
}

/// A valibot schema; a transform's arrow function is application code.
#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum ValibotSchema {
    String,
    Number,
    Object {
        entries: Vec<ValibotEntry>,
    },
    Pipe {
        schema: Box<ValibotSchema>,
        actions: Vec<ValibotAction>,
    },
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ValibotEntry {
    pub key: String,
    pub schema: ValibotSchema,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum ValibotAction {
    /// `v.transform((input) => ...)`: its parameter and body.
    Transform {
        params: Vec<String>,
        body: Vec<Stmt>,
    },
}

/// A module-level value: a `const`'s initializer, an `enum`'s object, a static field.
/// Evaluated once, at startup, before any other code of the application runs.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ScopeValue {
    /// Unique among the scope values; what [`Expr::Scope`] names.
    pub id: String,
    pub name: String,
    pub source: Source,
    pub value: Expr,
}

/// A top-level function of the application (`function f() {}`, `const f = () => ...`),
/// or a static method: code without `this`.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Helper {
    /// Unique among the helpers; what [`Expr::FunctionCall`] names.
    pub id: String,
    pub name: String,
    pub source: Source,
    pub params: Vec<String>,
    #[serde(rename = "async")]
    pub is_async: bool,
    pub body: Vec<Stmt>,
}

/// A plain class of the application that translated code creates with `new`: its
/// instances are JavaScript objects.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Entity {
    /// Unique among the entities; the class name unless taken.
    pub id: String,
    pub name: String,
    pub source: Source,
    /// `useDefineForClassFields`: the fields are defined (every declared one, with
    /// `undefined` if it has no initializer) rather than assigned.
    pub define_fields: bool,
    /// What the instance gets before the constructor's body runs, in declaration order.
    pub fields: Vec<EntityField>,
    /// The constructor's parameter names.
    pub params: Vec<String>,
    /// The constructor's body.
    pub constructor: Vec<Stmt>,
    pub getters: Vec<EntityGetter>,
    /// `@Expose()`d members, in member order (the top decorator's options).
    pub exposed: Vec<TransformerRule>,
    /// `@Exclude()`d members.
    pub excluded: Vec<TransformerRule>,
    /// `@Transform()` decorators, in member order, each member's top to bottom.
    pub transforms: Vec<EntityTransform>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EntityField {
    pub name: String,
    pub value: Expr,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EntityGetter {
    pub name: String,
    pub body: Vec<Stmt>,
}

/// A class-transformer decorator on `property`, with its `toClassOnly`/`toPlainOnly`.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TransformerRule {
    pub property: String,
    pub to_class_only: bool,
    pub to_plain_only: bool,
}

impl TransformerRule {
    /// Whether it applies to `instanceToPlain` (class-transformer's filter for
    /// `CLASS_TO_PLAIN`).
    pub fn to_plain(&self) -> bool {
        !self.to_class_only || self.to_plain_only
    }
}

/// `@Transform(({ value, ... }) => ...)` on `property`.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EntityTransform {
    pub property: String,
    /// The destructured names: `{ value: v }` is `{ name: "v", field: "value" }`.
    pub bindings: Vec<TransformBinding>,
    pub body: Vec<Stmt>,
    pub to_class_only: bool,
    pub to_plain_only: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TransformBinding {
    pub name: String,
    /// `value`, `key`, `obj` or `type`.
    pub field: String,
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
    /// `app.useGlobalPipes(...)`, `app.useGlobalGuards(...)` and
    /// `app.useGlobalInterceptors(...)`, in call order.
    pub globals: Vec<GlobalEnhancer>,
    /// The statements after `await app.listen()` (`console.log` of `await app.getUrl()`).
    pub after_listen: Vec<Stmt>,
    /// `app.setGlobalPrefix(prefix, options)`: the last prefix, with the last options
    /// given.
    pub global_prefix: Option<GlobalPrefix>,
    /// One entry per `app.enableShutdownHooks(signals)` call: the signal names given
    /// (empty for Nest's default list).
    pub shutdown_hooks: Vec<Vec<String>>,
    /// `NestFactory.create(M, { instrument })`: the package whose instrument it is.
    pub instrument: Option<Instrument>,
    /// `app.listen(port, host)`: the host, in the shape of the LIR's.
    #[serde(default)]
    pub host: Option<nest_ultrafast_lir::Host>,
    /// `app.enableCors(options)` or `NestFactory.create(M, { cors })`, resolved as the
    /// `cors` middleware reads its options (the LIR's shape).
    #[serde(default)]
    pub cors: Option<nest_ultrafast_lir::Cors>,
    /// `bootstrap().catch(handler)`: what the handler does (the LIR's shape).
    #[serde(default)]
    pub start_failure: Option<nest_ultrafast_lir::StartFailure>,
    /// The statements between `NestFactory.create()` and `app.listen()` that run code:
    /// `const config = app.get(ConfigService)`, a `Logger`'s lines, `app.useLogger()`.
    #[serde(default)]
    pub before_listen: Vec<Stmt>,
    /// The tokens of `app.get(token)` in `bootstrap()`, by [`Receiver::Provider`]'s index.
    #[serde(default)]
    pub providers: Vec<AppGet>,
    /// `app.listen(port, host)` with a host computed before it ([`Bootstrap::host`] is
    /// then `Value`).
    #[serde(default)]
    pub host_value: Option<Expr>,
    /// The `logger` option of `NestFactory.create()`.
    #[serde(default)]
    pub logger: Option<nest_ultrafast_lir::LoggerSetting>,
    /// `bufferLogs: true` of `NestFactory.create()`.
    #[serde(default)]
    pub buffer_logs: bool,
    /// The bootstrap's code sets the application's own logger (`app.useLogger(app.get(
    /// AppLogger))`): Nest's own lines are then computed for it.
    #[serde(default)]
    pub app_logger: bool,
    /// The `Logger` lines of the `.catch()` handler of `bootstrap()`.
    #[serde(default)]
    pub failure_handler: Vec<Stmt>,
    /// The bootstrap read as application code (M15): the id of the function of
    /// [`Program::functions`] that holds the entry file's statements, whose
    /// `NestFactory.create()` and `app` methods are [`Expr::Boot`]. The fields of the
    /// statement form (`port`, `beforeListen`, ...) are then unused.
    #[serde(default)]
    pub entry: Option<String>,
    /// The calls of that code whose effect the build fixed, in source order.
    #[serde(default)]
    pub sites: Vec<nest_ultrafast_lir::BootSite>,
    /// `rawBody` of `NestFactory.create()`.
    #[serde(default)]
    pub raw_body: bool,
    /// `bodyParser` of `NestFactory.create()` (`None`: Nest's default, `true`).
    #[serde(default)]
    pub body_parser: Option<bool>,
    /// `forceCloseConnections: true` of `NestFactory.create()` (M20).
    #[serde(default)]
    pub force_close_connections: bool,
    /// `abortOnError` of `NestFactory.create()` (`None`: Nest's default, `true`).
    #[serde(default)]
    pub abort_on_error: Option<bool>,
    /// The `app.useStaticAssets()` calls, by the index of their `boot` expression.
    #[serde(default)]
    pub static_assets: Vec<nest_ultrafast_lir::packages::serve_static::Options>,
    /// The installed `@nestjs/platform-express` wraps `useStaticAssets()` in
    /// `serveFiles()` (12.7.0 and later): [`nest_ultrafast_lir::Bootstrap::serve_files`].
    #[serde(default)]
    pub serve_files: bool,
    /// The installed Nest's releases (M18, `frontend/lib/versions.mjs` `releasesOf`): a
    /// switch the frontend leaves out is `true`.
    #[serde(default)]
    pub releases: nest_ultrafast_lir::Releases,
    /// `SwaggerModule.createDocument()` and `setup()`, as the build computed them.
    #[serde(default)]
    pub swagger: Option<Swagger>,
    /// `NestFactory.createApplicationContext()` (M19): a standalone application context.
    #[serde(default)]
    pub context: bool,
    /// `new FastifyAdapter()` (M23), with the installed Fastify's switches (the LIR's
    /// shape).
    #[serde(default)]
    pub fastify: Option<nest_ultrafast_lir::Fastify>,
}

/// What the frontend computed for the `SwaggerModule` calls: the LIR's
/// [`nest_ultrafast_lir::swagger::Swagger`], with the files' zstd frame in base64.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Swagger {
    pub documents: Vec<nest_ultrafast_lir::swagger::SwaggerDocument>,
    pub setups: Vec<nest_ultrafast_lir::swagger::SwaggerSetup>,
    #[serde(default)]
    pub assets: Vec<nest_ultrafast_lir::swagger::AssetRoot>,
    #[serde(default)]
    pub assets_size: u64,
    /// The files of `assets`, one after another, as one zstd frame (base64).
    #[serde(default)]
    pub zstd: Option<String>,
}

/// `app.get(token)` in `bootstrap()`.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AppGet {
    pub token: Token,
    /// The token's name, for messages.
    pub name: String,
    pub source: Source,
    /// No module of the application provides this class: on a standalone application
    /// context, `app.get()` throws Nest's `UnknownElementException` when it runs.
    #[serde(default)]
    pub missing: bool,
    /// `app.get(token, { strict: true })`: the id of the context's module, the only one
    /// whose providers count.
    #[serde(default)]
    pub strict_module: Option<String>,
}

/// The `instrument` option of `NestFactory.create()`: what a supported package's
/// factory returned (`ObserveInstrument` of `createObserveModule()`).
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Instrument {
    /// The package, `@nestjs/observe`.
    pub specifier: String,
    /// The property of the factory's result, `ObserveInstrument`.
    pub export: String,
}

/// `app.setGlobalPrefix(prefix, { exclude })`.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GlobalPrefix {
    pub prefix: String,
    pub exclude: Vec<ExcludedRoute>,
}

/// An entry of `exclude`, as Nest's `mapToExcludeRoute` compiles it. Both paths are
/// path-to-regexp 8 paths the frontend checked.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ExcludedRoute {
    /// What the routes are matched against: the path after Nest's legacy conversion,
    /// with a leading and no trailing slash.
    pub path: String,
    /// Where Nest mounts its not-found handler for it (`app.all(path)`): the converted
    /// path with a leading slash.
    pub mount: String,
    /// The `RequestMethod` member name (`ALL` for a plain path); `None` for a route
    /// object without a method, which Nest never matches.
    pub method: Option<String>,
}

/// Guards, interceptors or pipes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EnhancerKind {
    Guard,
    Interceptor,
    Pipe,
    /// An exception filter (`@UseFilters()` of a gateway).
    Filter,
}

/// An enhancer registered for the whole application.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GlobalEnhancer {
    pub kind: EnhancerKind,
    pub enhancer: Enhancer,
    pub source: Source,
}

/// A guard, interceptor or pipe as the application names it.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Enhancer {
    /// A class of the application: Nest creates it with its dependencies (an
    /// injectable of the module, or the provider of an `APP_*` entry).
    Class { class: String },
    /// `new X()` of a class of the application, created when the decorator runs.
    Instance { class: String },
    /// Nest's `ValidationPipe` (`new ValidationPipe(options)` or the class).
    ValidationPipe { options: ValidationOptions },
    /// Nest's `ParseIntPipe`, `ParseFloatPipe`, `ParseBoolPipe` or `ParseUUIDPipe`
    /// (the class, or `new X()` with options).
    ParsePipe {
        pipe: Pipe,
        #[serde(default)]
        options: ParseOptions,
    },
    /// Nest's `ClassSerializerInterceptor` with its default options.
    ClassSerializer,
    /// Nest's `StandardSchemaValidationPipe` (M21).
    StandardSchemaPipe { options: StandardSchemaPipeOptions },
    /// Nest's `StandardSchemaSerializerInterceptor` (M21) with its default schema
    /// ([`Program::schemas`] index), if given.
    StandardSchemaSerializer { schema: Option<u32> },
    /// Nest's `ParseFilePipe` (`new ParseFilePipe({ ... })`, `ParseFilePipeBuilder`'s
    /// `build()`, or the class).
    ParseFilePipe { options: ParseFileOptions },
    /// An enhancer class of a supported package (`CacheInterceptor`), created by Nest
    /// with its dependencies like a class of the application. A class a package makes
    /// per call (`FileInterceptor('file')`) has a name unique to the call and the
    /// call's options, as the package's frontend module read them.
    Package {
        specifier: String,
        name: String,
        #[serde(default)]
        options: Option<serde_json::Value>,
    },
}

/// `new StandardSchemaValidationPipe({ ... })`: the options given (`None`: not given);
/// `maxErrorMessagesLength` is resolved (1,000,000 when not given, `null` for
/// `Infinity`).
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StandardSchemaPipeOptions {
    pub transform: Option<bool>,
    pub validate_custom_decorators: Option<bool>,
    pub error_http_status_code: Option<u16>,
    pub max_error_messages_length: Option<f64>,
}

/// `new ValidationPipe({ ... })`: the options given, as boolean literals.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ValidationOptions {
    pub transform: Option<bool>,
    pub disable_error_messages: Option<bool>,
    pub whitelist: Option<bool>,
    pub forbid_non_whitelisted: Option<bool>,
    pub forbid_unknown_values: Option<bool>,
    pub skip_missing_properties: Option<bool>,
    pub stop_at_first_error: Option<bool>,
    pub validate_custom_decorators: Option<bool>,
    /// The [`Program::functions`] entry of `exceptionFactory`, which throws the exception
    /// it is to return.
    pub exception_factory: Option<String>,
}

/// `ParseFilePipe`'s options, as literals.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ParseFileOptions {
    /// One of the statuses of Nest's `HttpErrorByCode`.
    pub error_http_status_code: Option<u16>,
    pub file_is_required: Option<bool>,
    pub validators: Vec<FileValidator>,
    /// The installed @nestjs/common is 12.7.0 or later.
    pub from1270: bool,
}

/// A validator of `ParseFilePipe`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum FileValidator {
    /// `new MaxFileSizeValidator({ maxSize, message, errorMessage })`
    #[serde(rename_all = "camelCase")]
    MaxSize {
        max_size: f64,
        message: Option<String>,
        error_message: Option<String>,
    },
    /// `new FileTypeValidator({ fileType, skipMagicNumbersValidation, fallbackToMimetype,
    /// overrideMimeType, errorMessage })`
    #[serde(rename_all = "camelCase")]
    FileType {
        /// The string, or a regular expression literal's text (`/source/`).
        file_type: String,
        /// `fileType` is a regular expression.
        regexp: bool,
        error_message: Option<String>,
        skip_magic_numbers_validation: bool,
        fallback_to_mimetype: bool,
        override_mime_type: bool,
    },
}

/// `new ParseIntPipe({ ... })` and the like: the options given, as literals.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ParseOptions {
    /// One of the statuses of Nest's `HttpErrorByCode`.
    pub error_http_status_code: Option<u16>,
    pub optional: Option<bool>,
    /// `ParseUUIDPipe`'s `version`: `"1"` to `"8"` or `"all"`.
    pub version: Option<String>,
}

/// `{ provide: APP_GUARD | APP_INTERCEPTOR | APP_PIPE, useClass }` in `providers`.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AppEnhancer {
    pub kind: EnhancerKind,
    pub enhancer: Enhancer,
    pub source: Source,
}

/// Metadata set by `SetMetadata(key, value)` or a decorator made with
/// `Reflector.createDecorator()`.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MetadataEntry {
    pub key: MetaKey,
    /// A constant expression, evaluated once when the application starts.
    pub value: Expr,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum MetaKey {
    /// `SetMetadata('roles', ...)`
    String { value: String },
    /// `const Roles = Reflector.createDecorator()`: `id` names the decorator.
    Decorator { id: String },
}

/// A class used as the type of a handler parameter (`design:paramtypes`).
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Dto {
    pub id: String,
    pub name: String,
    /// What `console.log` prints for the class, when its declaration alone says that.
    #[serde(default)]
    pub printed: Option<String>,
    pub source: Source,
    /// Whether the class defines its fields (`useDefineForClassFields`): then `new Dto()`
    /// gives the instance every field, as `undefined`, before class-transformer copies
    /// the value's properties.
    pub define_fields: bool,
    /// The fields, in declaration order, with their class-validator decorators (none for
    /// a field without them).
    pub properties: Vec<DtoProperty>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DtoProperty {
    pub name: String,
    /// In the order class-validator registers them: bottom to top.
    pub rules: Vec<Rule>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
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

/// `design:paramtypes` of a handler parameter.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Metatype {
    Undefined,
    Global {
        name: String,
    },
    /// A class of the application, described in [`Program::dtos`].
    Class {
        id: String,
    },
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
    /// `app.listen(config.get('PORT'))`: a value computed before `app.listen()`.
    Value { value: Expr },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Fallback {
    /// `??`
    Nullish,
    /// `||`
    Falsy,
}

/// A module: a `@Module()` class, or one dynamic module of it (one call of a static
/// method that returns `{ module, ... }`), with the class's metadata first.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Module {
    /// Unique among all classes and modules; the class name unless taken.
    pub id: String,
    /// The class name.
    pub name: String,
    /// The id of the module class (`id` for a `@Module()` class itself).
    pub metatype: String,
    pub source: Source,
    /// `@Global()` on the class, or `global: true` in the dynamic module.
    pub global: bool,
    /// Module ids, in the order of the `imports` array.
    pub imports: Vec<ModuleEntry>,
    /// How many of the last `imports` come from the dynamic module object.
    pub dynamic_imports: usize,
    /// The `providers` array, in order (without the `APP_*` entries).
    pub providers: Vec<ProviderEntry>,
    /// Controller ids, in the order of the `controllers` array.
    pub controllers: Vec<ModuleEntry>,
    /// The `exports` array, in order.
    pub exports: Vec<ExportEntry>,
    /// `APP_GUARD`, `APP_INTERCEPTOR` and `APP_PIPE` entries of `providers`, in order.
    pub enhancers: Vec<AppEnhancer>,
    /// A dynamic module's method parameters, each with the argument of the call, which
    /// its providers' values and factories may use.
    pub args: Vec<ModuleArg>,
    /// A dynamic module of a supported package (`ServeStaticModule.forRoot(...)`):
    /// its metadata lists are empty, the package's module in `src/packages` knows the
    /// rest.
    #[serde(default)]
    pub package: Option<PackageModule>,
}

/// One call of a package's dynamic module method, as the frontend's package module
/// read it (`frontend/lib/packages/`).
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PackageModule {
    /// The import specifier, `@nestjs/serve-static`.
    pub specifier: String,
    /// The installed version, one the package's support lists.
    pub version: String,
    /// The exported class, `ServeStaticModule`.
    pub export: String,
    /// The static method, `forRoot`.
    pub method: String,
    /// The call's arguments, checked and written as JSON by the frontend's package
    /// module; their shape is the package's own.
    pub options: serde_json::Value,
}

/// A parameter of a dynamic module's method and the argument it gets.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ModuleArg {
    pub name: String,
    /// A constant expression, evaluated once when the application starts.
    pub value: Expr,
}

/// An entry of `providers`.
#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum ProviderEntry {
    /// A class listed by itself; `None` when it is `undefined` (a circular import).
    Class {
        class: Option<String>,
        name: String,
        source: Source,
    },
    /// `{ provide, useClass }`
    UseClass {
        token: Token,
        class: String,
        source: Source,
    },
    /// `{ provide, useValue }`
    UseValue {
        token: Token,
        value: Expr,
        source: Source,
    },
    /// `{ provide, useFactory, inject }`
    UseFactory {
        token: Token,
        factory: Function,
        inject: Vec<InjectEntry>,
        source: Source,
    },
    /// `{ provide, useExisting }`
    UseExisting {
        token: Token,
        existing: Token,
        source: Source,
    },
}

impl ProviderEntry {
    /// The class that Nest makes the instance of, if it is one of the application.
    pub fn class_id(&self) -> Option<&str> {
        match self {
            ProviderEntry::Class { class, .. } => class.as_deref(),
            ProviderEntry::UseClass { class, .. } => Some(class),
            _ => None,
        }
    }

    pub fn source(&self) -> &Source {
        match self {
            ProviderEntry::Class { source, .. }
            | ProviderEntry::UseClass { source, .. }
            | ProviderEntry::UseValue { source, .. }
            | ProviderEntry::UseFactory { source, .. }
            | ProviderEntry::UseExisting { source, .. } => source,
        }
    }
}

/// A `useFactory` function.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Function {
    pub params: Vec<String>,
    /// `objects[i]`: parameter `i` holds an instance whose methods the factory calls by
    /// name (its declared type is a class: `config: ConfigService`), else a value.
    pub objects: Vec<bool>,
    #[serde(rename = "async")]
    pub is_async: bool,
    pub body: Vec<Stmt>,
}

/// An entry of a factory's `inject`: a token, or `{ token, optional }`.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct InjectEntry {
    pub token: Token,
    pub optional: bool,
    pub source: Source,
}

/// An entry of `exports`: a token, or a module class (a [`Token::Class`] whose id is a
/// module's `metatype`).
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ExportEntry {
    pub token: Token,
    /// The entry as written.
    pub name: String,
    pub source: Source,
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
    /// `@UseGuards()`, `@UseInterceptors()` and `@UsePipes()` on the class, in order.
    pub guards: Vec<Enhancer>,
    pub interceptors: Vec<Enhancer>,
    pub pipes: Vec<Enhancer>,
    /// Metadata on the class, top decorator first.
    /// `@SerializeOptions({ schema })` of the class (M21): a [`Program::schemas`] index.
    #[serde(default)]
    pub serialize_schema: Option<u32>,
    pub metadata: Vec<MetadataEntry>,
    /// The constructor's body (M10), run once the instance has its dependencies and
    /// field initializers; empty when there is none.
    #[serde(default)]
    pub constructor: Vec<Stmt>,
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
    /// The constructor's body (M10), run once the instance has its dependencies and
    /// field initializers; empty when there is none.
    #[serde(default)]
    pub constructor: Vec<Stmt>,
    /// `@Catch()` of an exception filter: the names of its classes, empty for any error.
    #[serde(default)]
    pub catches: Option<Vec<String>>,
    /// `@WebSocketGateway()` (M24).
    #[serde(default)]
    pub gateway: Option<Gateway>,
}

/// A `@WebSocketGateway()` class: what its decorators say. Its methods, the message
/// handlers and hooks too, are [`Provider::methods`].
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Gateway {
    /// The arguments of the decorator, evaluated once at startup.
    pub port: Option<Expr>,
    pub options: Option<Expr>,
    /// The method that sets the properties with `@WebSocketServer()`, if there are any.
    #[serde(default)]
    pub set_server: Option<String>,
    pub guards: Vec<Enhancer>,
    pub interceptors: Vec<Enhancer>,
    pub pipes: Vec<Enhancer>,
    pub filters: Vec<Enhancer>,
    pub metadata: Vec<MetadataEntry>,
    /// In the order of the methods.
    pub handlers: Vec<MessageHandler>,
    /// `handleConnection()` and `handleDisconnect()` with `@UseFilters()` of their own.
    #[serde(default)]
    pub hook_filters: Vec<HookFilters>,
}

impl Gateway {
    /// Its guards, interceptors, exception filters and pipes in the order in which Nest
    /// collects them (`DependenciesScanner`): of each kind the class's, then the
    /// methods'; then the parameters' pipes.
    pub fn enhancers(&self) -> impl Iterator<Item = &Enhancer> {
        let handlers = || self.handlers.iter();
        let hooks = self.hook_filters.iter().flat_map(|h| &h.filters);
        (self.guards.iter())
            .chain(handlers().flat_map(|h| &h.guards))
            .chain(&self.interceptors)
            .chain(handlers().flat_map(|h| &h.interceptors))
            .chain(&self.filters)
            .chain(handlers().flat_map(|h| &h.filters))
            .chain(hooks)
            .chain(&self.pipes)
            .chain(handlers().flat_map(|h| &h.pipes))
            .chain(
                handlers()
                    .flat_map(|h| h.params.iter().flatten())
                    .flat_map(|p| &p.pipes),
            )
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HookFilters {
    pub method: String,
    pub filters: Vec<Enhancer>,
}

/// A method with `@SubscribeMessage(message)`.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MessageHandler {
    pub method: String,
    /// The argument of the decorator, evaluated once at startup.
    pub message: Expr,
    /// By position: `None` for one without a decorator beside others with one. When none has
    /// one, the client, the data and the acknowledgement.
    pub params: Vec<Option<Param>>,
    pub guards: Vec<Enhancer>,
    pub interceptors: Vec<Enhancer>,
    pub pipes: Vec<Enhancer>,
    pub filters: Vec<Enhancer>,
    pub metadata: Vec<MetadataEntry>,
    /// It has a parameter with `@Ack()`.
    #[serde(default)]
    pub acknowledges: bool,
}

/// A dependency: a constructor parameter (`private readonly cats: CatsService`), or a
/// property with `@Inject()`. Constructor parameters come first.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Dep {
    /// The parameter or property name.
    pub name: String,
    pub token: Token,
    /// `@Optional()`
    pub optional: bool,
    pub kind: DepKind,
    pub usage: Usage,
    pub source: Source,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DepKind {
    /// A constructor parameter that is not a property.
    Parameter,
    /// A constructor parameter property (`private readonly x: T`).
    ParameterProperty,
    /// A class property with `@Inject()`, set after the constructor.
    Property,
}

/// How the class's code uses a dependency, from its declared type.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Usage {
    /// A JavaScript value: read and written like a field.
    Value,
    /// An object whose methods are called: typed with class `class` of the application,
    /// or with another type that has methods (`None`).
    Object { class: Option<String> },
}

/// An injection token: what `@Inject()` names, or what `design:paramtypes` holds for a
/// constructor parameter.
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
    /// A provider of Nest's global core module, such as `Reflector`.
    Builtin { name: String },
    /// A string token (`@Inject('CONFIG')`).
    String { value: String },
    /// A symbol token: `id` names the `Symbol()` call (or the `const` holding it).
    Symbol { id: String, description: String },
    /// A class exported by a supported package (`EventEmitter2`), which its modules
    /// provide.
    Package { specifier: String, name: String },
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
    /// What each parameter is, when one is not a JavaScript value (empty: all are).
    #[serde(default)]
    pub param_kinds: Vec<ParamKind>,
    /// Declared `async`: a call runs the body up to its first `await` and returns a
    /// promise.
    #[serde(rename = "async")]
    pub is_async: bool,
    pub body: Vec<Stmt>,
    pub source: Source,
    /// Decorators of supported packages (`@OnEvent()`), in the order their metadata
    /// lists them (bottom to top).
    #[serde(default)]
    pub decorators: Vec<PackageDecorator>,
    /// `get name() { ... }` (M10): read as `this.name`, never called by name.
    #[serde(default)]
    pub getter: bool,
}

/// A decorator of a supported package on a method, as the frontend's package module
/// read it.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PackageDecorator {
    pub specifier: String,
    /// The exported decorator, `OnEvent`.
    pub name: String,
    /// The decorator's arguments, checked and written as JSON; their shape is the
    /// package's own.
    pub options: serde_json::Value,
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
    /// `@Sse()` (M20): Nest streams the events of the Observable it returns.
    #[serde(default)]
    pub sse: bool,
    /// The handler body.
    pub body: Vec<Stmt>,
    /// `@UseGuards()`, `@UseInterceptors()` and `@UsePipes()` on the handler.
    pub guards: Vec<Enhancer>,
    pub interceptors: Vec<Enhancer>,
    pub pipes: Vec<Enhancer>,
    /// Metadata on the handler, top decorator first.
    /// `@SerializeOptions({ schema })` of the handler (M21): a [`Program::schemas`] index.
    #[serde(default)]
    pub serialize_schema: Option<u32>,
    pub metadata: Vec<MetadataEntry>,
    /// `@Res()` (`owned`) or `@Res({ passthrough: true })` (`passthrough`), if any.
    #[serde(default)]
    pub response: Option<ResponseUse>,
    /// `@Render(view)` (M22).
    #[serde(default)]
    pub render: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ResponseUse {
    Passthrough,
    Owned,
}

/// A method parameter that the pipeline passes and translated code may only use in
/// set ways.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ParamKind {
    Value,
    /// `ExecutionContext`
    Context,
    /// `CallHandler`
    CallHandler,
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
    pub pipes: Vec<Enhancer>,
    /// The parameter's type, as `design:paramtypes` holds it.
    pub metatype: Metatype,
    /// The factory of a [`ParamDecorator::Custom`] decorator.
    pub factory: Option<ParamFactory>,
    /// The decorator's `schema` option (M21): a [`Program::schemas`] index.
    #[serde(default)]
    pub schema: Option<u32>,
}

/// `createParamDecorator((data, ctx) => ...)`: the factory, read for the `data` of one
/// use (the key of [`Param`]), which its body sees as a constant. Its parameters are
/// `data` and the `ExecutionContext`.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ParamFactory {
    /// The decorator's name, for messages.
    pub name: String,
    pub source: Source,
    pub params: Vec<String>,
    pub body: Vec<Stmt>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum ParamDecorator {
    Param,
    Query,
    Body,
    Headers,
    /// `@Ip()`
    Ip,
    /// A decorator made with `createParamDecorator()`.
    Custom,
    /// `@Req()` / `@Request()`
    Req,
    /// `@Res()` / `@Response()`
    Res,
    /// `@UploadedFile()`: `req.file`, which multer sets.
    UploadedFile,
    /// `@UploadedFiles()`: `req.files`.
    UploadedFiles,
    /// `@ConnectedSocket()` of a message handler, or its first parameter when none has a
    /// decorator.
    ConnectedSocket,
    /// `@MessageBody()`, or the second.
    MessageBody,
    /// The third parameter when none has a decorator, also of a handler that has fewer.
    Acknowledgement,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum Pipe {
    ParseIntPipe,
    ParseFloatPipe,
    ParseBoolPipe,
    #[serde(rename = "ParseUUIDPipe")]
    ParseUuidPipe,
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
    /// An error JavaScript itself throws here, such as the `ReferenceError` of
    /// `module.hot` in an ES module: `name: message`.
    ThrowError { name: String, message: String },
    /// `throw new <exception>(args)` for an exception class of `@nestjs/common`.
    /// `status` is `HttpException`'s status argument, which must be a constant.
    Throw {
        exception: String,
        args: Vec<Expr>,
        status: Option<u16>,
    },
    /// `while (test) body`, `for (; test; update) body` (its initializer is a statement
    /// before it), or with `post` `do body while (test)`. No `test`: forever.
    Loop {
        test: Option<Expr>,
        body: Vec<Stmt>,
        update: Option<Expr>,
        #[serde(default)]
        post: bool,
    },
    /// `for (const name of iterable) body`: `message` is V8's `TypeError` when the value
    /// is not iterable (`None`: V8 names the value's type).
    ForOf {
        name: String,
        iterable: Expr,
        message: Option<String>,
        body: Vec<Stmt>,
    },
    /// `switch (discriminant) { case test: body ... default: body }`, in source order.
    Switch {
        discriminant: Expr,
        cases: Vec<Case>,
    },
    /// `break;` (of the innermost loop or `switch`)
    Break,
    /// `continue;` (of the innermost loop)
    Continue,
    /// `try { body } catch (binding) { handler } finally { finalizer }` (`catch {` has
    /// no binding).
    Try {
        body: Vec<Stmt>,
        binding: Option<String>,
        handler: Option<Vec<Stmt>>,
        finalizer: Option<Vec<Stmt>>,
    },
    /// `throw e` of a caught error.
    Rethrow { value: Expr },
    /// `throw new Error(message)`, `TypeError` or `RangeError` (`class`).
    ThrowNew {
        class: String,
        message: Option<Expr>,
    },
}

/// A clause of a `switch`: `case test:` (or `default:` without a test) and its statements.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Case {
    pub test: Option<Expr>,
    pub body: Vec<Stmt>,
}

/// An entry of an array literal with spreads.
#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum ArrayItem {
    Item {
        value: Expr,
    },
    /// `...value`: `message` as in [`Stmt::ForOf`].
    Spread {
        value: Expr,
        message: Option<String>,
    },
}

/// The right side of `instanceof`.
#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum InstanceTarget {
    /// A class of the application and the classes of the application that extend it,
    /// by their (unique) names.
    Named { names: Vec<String> },
    /// `Array`
    Array,
    /// An HttpException class of `@nestjs/common`, or `Error`, `TypeError`,
    /// `RangeError`: only a caught error can be one.
    Exception { name: String },
    /// A built-in class with an internal slot: `Date`.
    Builtin { name: String },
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
    /// `array[index]`, `index` a number (the type checker's types).
    Index {
        object: Box<Expr>,
        index: Box<Expr>,
    },
    /// `object.property` where `property` is also a property of the built-in
    /// `prototypes` (`payload.sub`: `String.prototype.sub`): checked at run time.
    CheckedMember {
        object: Box<Expr>,
        property: String,
        prototypes: Vec<Prototype>,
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
    /// A module-level value ([`Program::scope`]).
    Scope {
        id: String,
    },
    /// A call of a top-level function ([`Program::functions`]).
    FunctionCall {
        function: String,
        args: Vec<Expr>,
    },
    /// `this.method(args)` or `this.dependency.method(args)`. `class` is the id of the
    /// class that declares the method, `None` when the dependency's type is not a class
    /// of the application (the method is called by name).
    MethodCall {
        receiver: Receiver,
        class: Option<String>,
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
    /// An arrow function as a value, passed to a package's runtime support that calls
    /// it later ([`Expr::Package`]: the callback of Prisma's `$transaction`). It reads
    /// only variables of the enclosing function that are never assigned again and
    /// assigns none (the frontend checks both), so a copy of them taken when the
    /// function value is made behaves as JavaScript's shared variables do.
    Function {
        params: Vec<String>,
        body: Vec<Stmt>,
        #[serde(rename = "async")]
        is_async: bool,
    },
    /// `NestFactory.create()` or a method of the application in bootstrap code read as
    /// application code ([`Bootstrap::entry`]): `args` are what the call pops, the
    /// application first.
    Boot {
        call: nest_ultrafast_lir::BootCall,
        args: Vec<Expr>,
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
    /// `name(args)`: a local `const name = (...) => ...`.
    LocalCall {
        name: String,
        args: Vec<Expr>,
    },
    /// `context.switchToHttp().getRequest()`
    ContextRequest {
        context: String,
    },
    /// `context.switchToHttp().getResponse().statusCode`
    ContextStatus {
        context: String,
    },
    /// `context.getType()`, `context.switchToWs().getClient()`, ...
    ContextMessage {
        context: String,
        part: nest_ultrafast_lir::MessagePart,
    },
    /// `super.catch(exception, host)` of a filter that extends `BaseWsExceptionFilter`.
    BaseWsFilter {
        exception: Box<Expr>,
        context: String,
    },
    /// `context.getClass().name` or `context.getHandler().name`
    ContextName {
        context: String,
        target: ReflectTarget,
    },
    /// `this.reflector.get(key, context.getHandler())`, `getAllAndOverride` or
    /// `getAllAndMerge` with `[context.getHandler(), context.getClass()]`.
    Reflect {
        method: ReflectMethod,
        key: MetaKey,
        context: String,
        targets: Vec<ReflectTarget>,
    },
    /// `request.query` on the object of `getRequest()` (Express's getter).
    RequestQuery {
        object: Box<Expr>,
    },
    /// `request.path` (Express's getter).
    RequestPath {
        object: Box<Expr>,
    },
    /// `res.status(201)`, `res.json(value)`, ...: a method of `@Res()`'s response object.
    ResponseCall {
        object: Box<Expr>,
        call: nest_ultrafast_lir::ResponseCall,
        args: Vec<Expr>,
    },
    /// `next.handle()` in an interceptor.
    Handle {
        next: String,
    },
    /// `source.pipe(map(...), tap(...))`
    RxPipe {
        source: Box<Expr>,
        callee: String,
        operators: Vec<RxOperator>,
    },
    /// `interval(ms)`, `timer(ms)`, `of(...values)`, `from(value)` or `EMPTY` of RxJS,
    /// returned by an `@Sse()` handler (M20).
    RxSource {
        source: RxSourceKind,
        args: Vec<Expr>,
    },
    /// `await app.getUrl()` after `app.listen()`.
    AppUrl,
    /// `new Entity(args)` of a class in [`Program::entities`].
    New {
        class: String,
        args: Vec<Expr>,
    },
    /// `this` in an entity's constructor or getter: the instance.
    This,
    /// `new Promise((resolve) => setTimeout(resolve, ms))`
    Delay {
        ms: Box<Expr>,
    },
    /// A line of `@nestjs/common`'s `Logger`: `logger.warn(args)` of `new
    /// Logger(context)` (`logger`: the context, `undefined` for `new Logger()`), or the
    /// static `Logger.warn(args)` (`logger` none). `timestamp`: the `Logger` was made
    /// with `{ timestamp: true }` (a field of a provider: `new Logger(X.name, options)`).
    Log {
        level: nest_ultrafast_lir::LogLevel,
        #[serde(default)]
        logger: Option<Box<Expr>>,
        #[serde(default)]
        timestamp: bool,
        args: Vec<Expr>,
    },
    /// `app.useLogger(setting)`; `context` is that of `new Logger(context)`.
    UseLogger {
        setting: nest_ultrafast_lir::LoggerSetting,
        #[serde(default)]
        context: Option<Box<Expr>>,
    },
    /// `app.flushLogs()`
    FlushLogs,
    /// `value?.rest`: `then` (the rest of the chain, which reads `value` as the local
    /// `name`) unless `value` is `null` or `undefined`, which makes it `undefined`.
    Optional {
        value: Box<Expr>,
        name: String,
        then: Box<Expr>,
    },
    /// `value == null`
    IsNullish {
        value: Box<Expr>,
    },
    /// `typeof value`
    TypeOf {
        value: Box<Expr>,
    },
    /// `value instanceof target`
    InstanceOf {
        value: Box<Expr>,
        target: InstanceTarget,
    },
    /// The elements an iterator of `value` yields ([`Stmt::ForOf`]'s `message`): an
    /// array or a string as an array, a `Map`, `Set` or iterator as an iterator.
    Iterable {
        value: Box<Expr>,
        message: Option<String>,
    },
    /// `array[index]` of an [`Expr::Iterable`]'s array.
    Element {
        array: Box<Expr>,
        index: u32,
    },
    /// The elements of an [`Expr::Iterable`]'s array from `start` on (`...rest`).
    RestFrom {
        array: Box<Expr>,
        start: u32,
    },
    /// An object pattern's `...rest`: `value` without the properties `excluded`.
    ObjectRest {
        value: Box<Expr>,
        excluded: Vec<String>,
    },
    /// `value`, checked not to be `null` or `undefined` before an object pattern reads
    /// it (V8's message names `property` and the source `text`, a parameter none).
    Coercible {
        value: Box<Expr>,
        property: Option<String>,
        text: Option<String>,
    },
    /// An array literal with spreads.
    SpreadArray {
        items: Vec<ArrayItem>,
    },
    /// `e.getStatus()` or `e.getResponse()` of a caught error that is an HttpException
    /// where it is read; `e.message`, `e.name`, `String(e)` or `e.stack` (a `Logger`
    /// argument) of any caught error, exact or refused at run time.
    Caught {
        read: CaughtRead,
        value: Box<Expr>,
    },
    /// A function of a package's runtime support that the frontend calls in code it
    /// wrote for a package's base class (`super(options)` of a passport strategy,
    /// `AuthGuard`'s `canActivate`): `function` names it (`passport.authenticate`).
    Package {
        function: String,
        args: Vec<Expr>,
    },
    /// A call of a JavaScript built-in that the frontend's registry
    /// (`frontend/lib/builtins.mjs`) resolved by its declaration: `id` names it
    /// (`String.prototype.trim`, `Math.max`), `this` is a prototype method's receiver,
    /// `prototypes` the built-in prototypes with a property of the method's name and
    /// `callee` the source text, for V8's messages.
    Builtin {
        id: String,
        this: Option<Box<Expr>>,
        args: Vec<Expr>,
        callee: String,
        #[serde(default)]
        prototypes: Vec<Prototype>,
        /// The arrow functions passed to it (`map.forEach(callback)`, `Array.from(items,
        /// mapFn)`), called synchronously by the built-in.
        #[serde(default)]
        callbacks: Vec<Expr>,
    },
}

/// What [`Expr::Caught`] reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CaughtRead {
    Status,
    Response,
    Message,
    Name,
    String,
    Stack,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ReflectTarget {
    Handler,
    Class,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ReflectMethod {
    Get,
    GetAllAndOverride,
    GetAllAndMerge,
}

/// `map(callback)` or `tap(callback)`; `captures` are the method's locals the callback
/// reads (it runs later, after the method returned).
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RxOperator {
    pub kind: RxOperatorKind,
    /// The arrow function of `map`, `tap` and `filter`.
    #[serde(default)]
    pub callback: Option<Expr>,
    #[serde(default)]
    pub captures: Vec<String>,
    /// The count of `take(count)`.
    #[serde(default)]
    pub count: Option<Expr>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RxOperatorKind {
    Map,
    Tap,
    Filter,
    Take,
}

/// The RxJS sources an `@Sse()` handler may return (M20).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RxSourceKind {
    Interval,
    Timer,
    Of,
    From,
    Empty,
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
    /// What `app.get()` returned in `bootstrap()`: [`Bootstrap::providers`]`[index]`.
    Provider { index: u32 },
    /// A factory's parameter that holds the instance `inject` gives it
    /// ([`Function::objects`]): called by name. `class` of the call is the parameter's
    /// declared class, if it is one of the application.
    Local { name: String },
    /// `app.get(X).method(...)` in the bootstrap's code: `object` is evaluated first and
    /// called by name; `callee` is its source, for V8's messages.
    Value { object: Box<Expr>, callee: String },
}

/// A built-in prototype other than `Object.prototype` ([`Expr::CheckedMember`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Prototype {
    String,
    Array,
    Number,
    Boolean,
    Promise,
    Object,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ArrayMethod {
    Push,
    Find,
    FindIndex,
    Filter,
    Map,
    Some,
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
    /// `array[index]` with a number `index`
    Index { object: Box<Expr>, index: Box<Expr> },
    /// A module-level value ([`Program::scope`]): a static field.
    Scope { id: String },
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
    #[serde(rename = "Date.now")]
    DateNow,
    /// `parseInt(value)`, or `parseInt(value, 10)` with a second argument.
    #[serde(rename = "parseInt")]
    ParseInt,
    #[serde(rename = "isNaN")]
    IsNaN,
    /// `randomUUID()` of `node:crypto`.
    #[serde(rename = "crypto.randomUUID")]
    RandomUuid,
    /// `Object.assign(target, ...sources)`
    #[serde(rename = "Object.assign")]
    ObjectAssign,
    /// `process.env.NAME`: the one argument is the name, a string.
    #[serde(rename = "process.env")]
    ProcessEnv,
}
