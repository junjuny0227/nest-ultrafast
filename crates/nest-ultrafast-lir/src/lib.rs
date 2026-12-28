//! The lowered program (LIR) of a NestJS application.
//!
//! The translator lowers the frontend's IR once, applying Nest's semantics (route paths,
//! registration order, the dependency injection graph, which methods are lifecycle
//! hooks, how a handler parameter is read) and turning every method body into
//! instructions for a small stack machine ([`Op`]). The engine runs a [`Program`]; the
//! native backend prints Rust from the same program, so both backends share one
//! lowering (see docs/architecture.md, "One lowering, two backends").
//!
//! A program travels as JSON ([`encode`], [`decode`]) inside the application binary
//! ([`payload`]). [`LIR_VERSION`] changes with every incompatible change of these
//! types, and an engine refuses a program of another version.

use serde::{Deserialize, Serialize};

mod number;
pub mod packages;
pub mod payload;
pub mod swagger;
mod verify;

pub use verify::verify;

/// The version of the types below. Bump it on every change an older engine could not
/// read (or would read differently).
pub const LIR_VERSION: u32 = 34;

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
    /// `i < classes.len()` (the graph lists the packages' classes after them, then
    /// classes that are only tokens).
    pub classes: Vec<Class>,
    pub functions: Vec<Function>,
    /// The arguments of dynamic modules (`X.forRoot(value)`): zero-parameter functions
    /// evaluated once at startup, in order; [`Op::LoadGlobal`] reads them.
    pub globals: Vec<FuncId>,
    /// The module-level values the code reads (`const`s, `enum`s, static fields):
    /// zero-parameter functions evaluated once at startup, in the order Node evaluates
    /// them while the files load, before any other code; [`Op::LoadScope`] reads one and
    /// [`Op::StoreScope`] assigns it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scope: Vec<FuncId>,
    /// `useValue` providers by [`Provide::Value`] index: zero-parameter functions.
    pub values: Vec<FuncId>,
    /// `useFactory` functions by [`Provide::Factory`] index.
    pub factories: Vec<FuncId>,
    /// Classes used as the type of a handler parameter (`metadata.metatype`).
    pub dtos: Vec<Dto>,
    /// Plain classes that code creates with `new` ([`Op::New`]): their instances are
    /// JavaScript objects.
    pub entities: Vec<Entity>,
    /// `new X()` enhancers (`@UseGuards(new RolesGuard())`): instances of classes of
    /// the application (by class index) created once at startup, in this order, before
    /// the container starts; [`Enhancer::Instance`] refers to them by index.
    pub instances: Vec<u32>,
    /// The supported packages the application uses ([`packages`]).
    pub packages: Vec<Package>,
    /// The zod and valibot schemas of `@Body({ schema })` and `@SerializeOptions({
    /// schema })` (M21), read at build time; [`Param::schema`] and
    /// [`Enhancer::StandardSchemaSerializer`] refer to them by index.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub schemas: Vec<Schema>,
    /// The packages' classes: [`Graph::classes`]`[classes.len() + i]` is
    /// `package_classes[i]`. The graph's classes after them are only tokens (a class
    /// that the program names but no module lists): the container never creates them.
    pub package_classes: Vec<PackageClass>,
    /// In Nest's registration order: Express uses the first match.
    pub routes: Vec<Route>,
    /// The gateways (M24) in the order Nest registers them: by module, then provider.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub gateways: Vec<Gateway>,
    /// What the installed packages do for them; with [`Program::gateways`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gateway_releases: Option<GatewayReleases>,
    /// Bytes that travel after the program's JSON ([`encode`]): the zstd frame of the
    /// files [`swagger::Swagger::assets`] describes. Empty without them.
    #[serde(skip)]
    pub blob: Vec<u8>,
}

/// A supported package the application uses. `data` is what the package's support
/// needs from the whole application (the `@OnEvent()` listeners), in the package's own
/// shape ([`packages`]).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Package {
    /// The import specifier: `@nestjs/cache-manager`.
    pub specifier: String,
    pub data: serde_json::Value,
}

/// A class a package contributes to the container (`CACHE_MANAGER`, `EventEmitter2`,
/// `CacheInterceptor`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PackageClass {
    /// Index into [`Program::packages`].
    pub package: u32,
    /// The class as the package names it.
    pub name: String,
    /// What the package makes the instance from, in the package's own shape
    /// ([`packages`]); `None` for a class that is only a token (no provider creates
    /// it under its own name).
    pub factory: Option<serde_json::Value>,
}

/// The middleware a package module mounts in its `onModuleInit`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PackageLayers {
    /// Index into [`Program::packages`].
    pub package: u32,
    /// In the package's own shape ([`packages`]).
    pub config: serde_json::Value,
}

/// A plain class of the application that code creates with `new`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Entity {
    pub name: String,
    pub source: Source,
    /// The field initializers, then the constructor's body, with the new object as
    /// `this` ([`Op::This`]); what it returns is dropped.
    pub constructor: FuncId,
    /// `get name() { ... }` on the prototype: zero-parameter functions with the
    /// instance as `this`.
    pub getters: Vec<MethodRef>,
    /// The class-transformer metadata that applies to `instanceToPlain`, as
    /// `ClassSerializerInterceptor` reads it: `@Expose()`d and `@Exclude()`d properties.
    pub exposed: Vec<String>,
    pub excluded: Vec<String>,
    /// `@Transform()` functions by property, each list in the order class-transformer
    /// applies them. Each takes `value`, `key` and `obj`.
    pub transforms: Vec<PropertyTransforms>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PropertyTransforms {
    pub property: String,
    pub functions: Vec<FuncId>,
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
    /// What package modules mount in `onModuleInit`, in Nest's hook order, after the
    /// routes.
    pub layers: Vec<PackageLayers>,
    /// The statements after `await app.listen()`: a function of one parameter, the URL
    /// `app.getUrl()` resolves to.
    pub after_listen: Option<FuncId>,
    /// The host given to `app.listen(port, host)`; every interface without one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host: Option<Host>,
    /// `app.enableCors(options)` or the `cors` option of `NestFactory.create()`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cors: Option<Cors>,
    /// `bootstrap().catch(handler)` whose handler ends with `process.exit()`: the
    /// status of a failed start; without one, Node prints the rejection and exits with
    /// status 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_failure: Option<StartFailure>,
    /// The statements between `NestFactory.create()` and `app.listen()` that run code
    /// (`app.get(ConfigService)`, a `Logger`'s lines, `app.useLogger()`): a function
    /// without parameters, called once the instances are created and before the
    /// lifecycle hooks, as Nest's `listen()` runs `init()` after them. With
    /// [`Port::Value`] or [`Host::Value`] it returns `[port, host]`, what the
    /// application gives `app.listen()`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before_listen: Option<FuncId>,
    /// What `app.get(token)` returns in `bootstrap()`, by [`Op::CallProvider`]'s index.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub providers: Vec<BootstrapProvider>,
    /// The `logger` option of `NestFactory.create()`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub logger: Option<LoggerSetting>,
    /// `bufferLogs: true`: the lines of Nest's `Logger` wait in a buffer from
    /// `NestFactory.create()` until `app.useLogger()`, or the end of `init()`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub buffer_logs: bool,
    /// The `Logger` lines of the `.catch()` handler of `bootstrap()` ([`StartFailure`]):
    /// a function without parameters, called when the start fails, before the exit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure_handler: Option<FuncId>,
    /// The bootstrap read as application code: the entry file's statements, a function
    /// without parameters whose `NestFactory.create()` and `app` methods are
    /// [`Op::Boot`]. With it, [`Bootstrap::port`], [`Bootstrap::host`],
    /// [`Bootstrap::cors`], [`Bootstrap::before_listen`] and [`Bootstrap::after_listen`]
    /// are unused: the code computes them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entry: Option<FuncId>,
    /// The calls of the entry's code whose effect the build fixed
    /// (`app.useGlobalPipes()`, `app.setGlobalPrefix()`, `app.enableShutdownHooks()`), in
    /// source order: each must run once, in this order, before `app.listen()`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sites: Vec<BootSite>,
    /// `rawBody: true` of `NestFactory.create()`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub raw_body: bool,
    /// `forceCloseConnections: true` of `NestFactory.create()` (M20): Express's adapter
    /// destroys every open connection, busy or idle, when the application closes.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub force_close_connections: bool,
    /// `bodyParser: false` of `NestFactory.create()`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub no_body_parser: bool,
    /// `abortOnError: false` of `NestFactory.create()`: Nest's `ExceptionsZone` rethrows
    /// an error of `NestFactory.create()` or of a synchronous method of the application
    /// to the application, instead of ending the process with status 1.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub no_abort_on_error: bool,
    /// What each `app.useStaticAssets(path, options)` mounts ([`BootCall::Static`]):
    /// `rootPath` is the path, `serveRoot` the prefix. On Fastify, `useStaticAssets({
    /// root, prefix, ...options })`: `rootPath` is `root`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub static_assets: Vec<packages::serve_static::Options>,
    /// The installed `@nestjs/platform-express` is 12.7.0 or later: its
    /// `useStaticAssets()` (also the one `SwaggerModule.setup()` calls) wraps
    /// `express.static` in `serveFiles()`, which passes a path that is not in plain form
    /// (a backslash, an empty or dot segment, an escaped `/`, `\`, letter, digit or
    /// `-._~`) on to the next handler instead of serving it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub serve_files: bool,
    /// For an application with its own logger ([`LoggerSetting::App`]): the lines
    /// `RoutesResolver` and `RouterExplorer` write when `init()` mounts the routes, in
    /// their order (empty otherwise).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub route_lines: Vec<NestLine>,
    /// `SwaggerModule.createDocument()` and `SwaggerModule.setup()` as the build computed
    /// them ([`BootCall::SwaggerDocument`], [`BootCall::Swagger`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub swagger: Option<swagger::Swagger>,
    /// The installed Nest's releases (M18): left out when every switch is `true`.
    #[serde(default, skip_serializing_if = "Releases::is_latest")]
    pub releases: Releases,
    /// `NestFactory.createApplicationContext()` (M19): a standalone application context.
    /// [`BootCall::Create`] runs `init()`'s lifecycle hooks too, nothing listens, and the
    /// process ends once the entry's code settled and no timer or I/O is pending.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub context: bool,
    /// `new FastifyAdapter()` given to `NestFactory.create()` (M23): the application runs
    /// on `@nestjs/platform-fastify`. Only with [`Bootstrap::entry`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fastify: Option<Fastify>,
}

/// The installed Fastify, as switches of what changed inside the supported range
/// (`nest_ultrafast_runtime::fastify::Options`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Fastify {
    /// fastify 5.12.10 or later: a `Content-Type` with parameters that do not parse is
    /// not valid (415).
    pub strict_media_type: bool,
}

/// The installed Nest's releases, as switches of what changed below Nest core 12.5.0
/// (`frontend/lib/versions.mjs` `MODELLED_IN`, `releasesOf`): each `true` when every
/// package it is about is installed at the release that changed it, or later. The
/// runtime answers as that release does (`nest_ultrafast_runtime::releases`); it never
/// reads a version. [`Default`]: every switch `true`, the newest behaviour.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Releases {
    /// R1: `@nestjs/platform-express` 12.0.2 mounts Nest's 404 handler under a global
    /// prefix without a leading slash (before, Express's HTML 404 answers there).
    #[serde(default = "fixed")]
    pub prefix_not_found: bool,
    /// R2: `@nestjs/core` and `@nestjs/platform-express` 12.1.3 mount Nest's 404
    /// handler on the excluded paths of the global prefix.
    #[serde(default = "fixed")]
    pub excluded_not_found: bool,
    /// R3: `@nestjs/common` 12.0.2: the built-in `HttpException` subclasses put
    /// `errorCode` of their options in the body.
    #[serde(default = "fixed")]
    pub builtin_error_code: bool,
    /// R4: `@nestjs/common` 12.0.2: `ParseUUIDPipe` `version: '3'` requires the RFC
    /// variant.
    #[serde(default = "fixed")]
    pub uuid_v3_variant: bool,
    /// R4: `@nestjs/common` 12.0.3: `ParseUUIDPipe` `'all'` (the default) is a v1-v8
    /// UUID with the RFC variant, or the nil or max UUID (before, any 8-4-4-4-12
    /// hexadecimal string).
    #[serde(default = "fixed")]
    pub uuid_all: bool,
    /// R5-R7: `@nestjs/common` 12.1.1: `fatal` to stderr with its stack,
    /// `NEST_LOG_LEVEL`, and a `Logger` following levels set after its first use.
    #[serde(default = "fixed")]
    pub console_logger_1211: bool,
    /// R8: `@nestjs/common` 12.2.0: how `ConsoleLogger.error(message, x)` tells a stack
    /// from a context.
    #[serde(default = "fixed")]
    pub logger_args: bool,
    /// R9: `@nestjs/common` 12.2.0: `ValidationPipe` strips a `constructor` key with a
    /// falsy value too.
    #[serde(default = "fixed")]
    pub strip_falsy_constructor: bool,
    /// R10: express 5.3.0 is installed (`@nestjs/platform-express` 12.2.0 and later):
    /// `res.redirect()`'s HTML document, `res.send()`'s Content-Type through content-
    /// type 2, no Content-Length beside a Transfer-Encoding.
    #[serde(default = "fixed")]
    pub express_53: bool,
    /// R11: `@nestjs/core` 12.4.1: a provider's hierarchy level (the order of the
    /// lifecycle hooks) counts its property-injected dependencies too.
    #[serde(default = "fixed")]
    pub property_hierarchy: bool,
    /// R12: `@nestjs/core` 12.1.3: a failed `init()` flushes the lines `bufferLogs`
    /// kept.
    #[serde(default = "fixed")]
    pub flush_on_init_failure: bool,
    /// R13: `@nestjs/core` 12.1.1: `init()` flushes the buffered lines, so an
    /// application logger that throws while they are replayed makes `app.listen()`
    /// reject (before, only the callback of the server's `listen()` flushed them, and
    /// the throw is uncaught there).
    #[serde(default = "fixed")]
    pub listen_flush: bool,
    /// R3 (core): `@nestjs/core` 12.0.2: the exception filter adds `errorCode` to the body
    /// of an `HttpException` whose response is not an object.
    #[serde(default = "fixed")]
    pub filter_error_code: bool,
    /// U2: `@nestjs/platform-express` 12.1.2: `reply()` takes a Content-Type set before
    /// it for JSON by its media type (`isJsonContentType`: `+json` too, any case).
    #[serde(default = "fixed")]
    pub json_content_type: bool,
    /// U2: `@nestjs/platform-express` 12.2.0: `reply()` also warns for an object body
    /// without its own `statusCode` when the status is 400 or more.
    #[serde(default = "fixed")]
    pub object_body_warning: bool,
    /// S1: `@nestjs/core` 12.1.3: an event stream (`@Sse()`, M20) sends `Expires: 0`
    /// (before, `Expire: 0`), serializes `data` that is no string before writing (before,
    /// a number or boolean stopped the stream), gives an event without `id` its id on a
    /// copy (before, on the event itself), and commits its headers when the producer
    /// completes without an event (before, the response ended as an empty 200).
    #[serde(default = "fixed")]
    pub sse_message_copy: bool,
    /// S2: `@nestjs/core` 12.2.0: an error after an event stream's headers is written as
    /// an `error` event with an HttpException's message or `Internal server error`, and
    /// logged unless it is an HttpException (before, the message of any `Error`, the
    /// value itself otherwise, and no log line).
    #[serde(default = "fixed")]
    pub sse_error_event: bool,
    /// V1 (M21): `@nestjs/common` 12.1.0: `StandardSchemaValidationPipe` prints an
    /// object path segment by its `key` (before, `[object Object]`).
    #[serde(default = "fixed")]
    pub schema_path_keys: bool,
    /// V2 (M21): `@nestjs/common` 12.5.0: `StandardSchemaValidationPipe` cuts its
    /// messages at `maxErrorMessagesLength` characters.
    #[serde(default = "fixed")]
    pub schema_messages_cut: bool,
    /// V3 (M21): `@nestjs/common` 12.7.0: `StandardSchemaSerializerInterceptor`
    /// serializes an array's items one at a time and cuts its error's messages.
    #[serde(default = "fixed")]
    pub schema_items_in_turn: bool,
    /// W1 (M22): `@nestjs/platform-express` 12.5.0: `@Render()` gives Express a copy of
    /// what the handler returned; before, `res.render()` leaves `_locals` on it.
    #[serde(default = "fixed")]
    pub render_copies: bool,
    /// W2 (M22): handlebars 4.7.10: `{{value}}` of an object calls its `toHTML` only when
    /// it is a function; before, any truthy one (a `TypeError` for a string).
    #[serde(default = "fixed")]
    pub to_html_checked: bool,
    /// W3 (M22): hbs 4.4.0: a message of its own for a view's data with a `settings` that
    /// has no views directory; before, the `TypeError` of using it.
    #[serde(default = "fixed")]
    pub view_settings_checked: bool,
    /// C1 (M23): `@nestjs/platform-express` 12.7.0: responses sent once the application
    /// shuts down have `Connection: close` and end their connection.
    #[serde(default = "fixed")]
    pub closes_on_shutdown: bool,
}

fn fixed() -> bool {
    true
}

impl Releases {
    /// Every switch `true`.
    pub const LATEST: Releases = Releases {
        prefix_not_found: true,
        excluded_not_found: true,
        builtin_error_code: true,
        uuid_v3_variant: true,
        uuid_all: true,
        console_logger_1211: true,
        logger_args: true,
        strip_falsy_constructor: true,
        express_53: true,
        property_hierarchy: true,
        flush_on_init_failure: true,
        listen_flush: true,
        filter_error_code: true,
        json_content_type: true,
        object_body_warning: true,
        sse_message_copy: true,
        sse_error_event: true,
        schema_path_keys: true,
        schema_messages_cut: true,
        schema_items_in_turn: true,
        render_copies: true,
        to_html_checked: true,
        view_settings_checked: true,
        closes_on_shutdown: true,
    };

    /// Whether every switch is `true` (then the LIR leaves the record out).
    pub fn is_latest(&self) -> bool {
        *self == Self::LATEST
    }
}

impl Default for Releases {
    fn default() -> Self {
        Self::LATEST
    }
}

/// A `LOG` line of Nest's own logger ([`Bootstrap::route_lines`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NestLine {
    pub context: String,
    pub message: String,
}

/// A call of the bootstrap's code whose effect the build fixed ([`Bootstrap::sites`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BootSite {
    /// The call, `app.useGlobalPipes()`, for messages.
    pub call: String,
    /// `file:line:column`.
    pub at: String,
}

/// What an [`Op::Boot`] does ([`Bootstrap::entry`]). Each pops what it says, then pushes
/// its result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum BootCall {
    /// `NestFactory.create(M, options)` (`createApplicationContext()` with
    /// [`Bootstrap::context`]); with `cors`, pops the `cors` option computed at startup.
    /// Pushes the application.
    Create { cors: bool },
    /// `app.get(token)`: pops the application (or a context `app.select()` returned);
    /// pushes [`Bootstrap::providers`]`[provider]`.
    Get { provider: u32 },
    /// `app.select(module)` of a standalone application context: pops the context;
    /// pushes the selected one, or throws Nest's `UnknownModuleException` for the class
    /// `missing` when no module of the container is that module.
    Select {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        missing: Option<String>,
    },
    /// `app.close()` of a standalone application context: pops it; runs the shutdown
    /// hooks (`onModuleDestroy`, `beforeApplicationShutdown`, `onApplicationShutdown`,
    /// no signal) and pushes the promise of `undefined`.
    Close,
    /// `app.init()` of a standalone application context, which
    /// `createApplicationContext()` initialized: pops it and pushes a promise of it.
    Init,
    /// `app.resolve(token)` of a provider that is no transient: as [`BootCall::Get`],
    /// through the promise Nest's async `resolve()` returns.
    Resolve { provider: u32 },
    /// A call of [`Bootstrap::sites`]`[site]`: pops the application.
    Site { site: u32 },
    /// `app.enableCors(options)`: pops the options (with `options`), then the
    /// application.
    EnableCors { options: bool },
    /// `app.listen(port, host, callback)`: pops the callback (a function value, with
    /// `callback`), the host (with `host`), the port and the application.
    Listen { host: bool, callback: bool },
    /// `app.getUrl()`: pops the application.
    Url,
    /// `app.set(setting, value)`, `app.enable/disable(setting)` (the value `true` or
    /// `false`), also on `app.getHttpAdapter().getInstance()`: pops the value and the
    /// application.
    Set {
        setting: ExpressSetting,
        /// On the Express instance (`app.getHttpAdapter().getInstance()`), outside Nest's
        /// `ExceptionsZone`.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        express: bool,
    },
    /// `app.useBodyParser(parser, options)` (`nest`: with Nest's `rawBody`) or
    /// `app.use([path, ]json(options))`: pops the options (with `options`), the path (with
    /// `mounts`) and the application.
    BodyParser {
        parser: BodyParserKind,
        nest: bool,
        mounts: bool,
        options: bool,
        /// On the Express instance (`app.getHttpAdapter().getInstance()`), outside Nest's
        /// `ExceptionsZone`.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        express: bool,
    },
    /// `app.useStaticAssets(path, options)`: [`Bootstrap::static_assets`]`[index]`; pops
    /// the application.
    Static { index: u32 },
    /// `app.setBaseViewsDir(dirs)` (M22): pops the application.
    Views {
        dirs: Vec<ViewsDir>,
        /// The application gave an array, which Express keeps (and prints) as one.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        list: bool,
    },
    /// `app.setViewEngine('hbs')` (M22): pops the application.
    ViewEngine,
    /// `app.setViewEngine({ engine: { handlebars }, templates })` on Fastify (M23): pops
    /// the application.
    FastifyViews { templates: ViewsDir },
    /// `app.use([path, ]fn)` of a function of the application with `params` parameters
    /// (4: error middleware): pops the function value, the path (with `mounts`) and the
    /// application.
    Use {
        mounts: bool,
        params: u32,
        /// On the Express instance (`app.getHttpAdapter().getInstance()`), outside Nest's
        /// `ExceptionsZone`.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        express: bool,
    },
    /// `app.use([path, ]helmet(options))`: the calls helmet's middleware makes for these
    /// options, worked out at build time; pops the path (with `mounts`) and the
    /// application.
    Helmet {
        mounts: bool,
        headers: Vec<HeaderChange>,
        /// On the Express instance (`app.getHttpAdapter().getInstance()`), outside Nest's
        /// `ExceptionsZone`.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        express: bool,
    },
    /// `app.use([path, ]cookieParser(secret))`: pops the secret (with `secret`), the path
    /// (with `mounts`) and the application.
    CookieParser {
        mounts: bool,
        secret: bool,
        /// On the Express instance (`app.getHttpAdapter().getInstance()`), outside Nest's
        /// `ExceptionsZone`.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        express: bool,
    },
    /// `app.useWebSocketAdapter(new WsAdapter(app, options))` (M24), or `IoAdapter`: pops the options (with
    /// `options`) and the application.
    WebSocketAdapter { options: bool },
    /// `next()` / `next(err)` of the application's middleware: pops the error (a caught
    /// error, with `error`).
    Next { error: bool },
    /// `SwaggerModule.createDocument(app, config, options)`:
    /// [`swagger::Swagger::documents`]`[index]`, computed by the build; pops the
    /// application and pushes `undefined` (the code only passes it on to `setup()`).
    SwaggerDocument { index: u32 },
    /// `SwaggerModule.setup(path, app, document, options)`:
    /// [`swagger::Swagger::setups`]`[index]`; pops the application.
    Swagger { index: u32 },
}

/// `res.setHeader(name, value)` (`value`) or `res.removeHeader(name)` of helmet's
/// middleware ([`BootCall::Helmet`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HeaderChange {
    pub name: String,
    pub value: Option<String>,
}

/// A directory of `app.setBaseViewsDir()` ([`BootCall::Views`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ViewsDir {
    pub base: ViewsBase,
    pub path: String,
}

/// What a [`ViewsDir`] is relative to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ViewsBase {
    /// The application's directory (`join(__dirname, '..', 'views')`).
    App,
    /// `process.cwd()` when the call runs (`resolve('views')`).
    Cwd,
    /// Nothing: a string as written, which Express resolves against `process.cwd()` when
    /// it looks a view up, and prints as it is.
    Given,
}

/// An Express setting [`BootCall::Set`] sets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ExpressSetting {
    TrustProxy,
    XPoweredBy,
    Etag,
    QueryParser,
}

/// A parser of body-parser ([`BootCall::BodyParser`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BodyParserKind {
    Json,
    Urlencoded,
    Text,
    Raw,
}

impl BootCall {
    /// How many values the call pops.
    pub fn arity(&self) -> usize {
        match *self {
            BootCall::Create { cors } => usize::from(cors),
            BootCall::Get { .. }
            | BootCall::Resolve { .. }
            | BootCall::Select { .. }
            | BootCall::Close
            | BootCall::Init
            | BootCall::Site { .. }
            | BootCall::Url
            | BootCall::Static { .. }
            | BootCall::Views { .. }
            | BootCall::ViewEngine
            | BootCall::FastifyViews { .. }
            | BootCall::SwaggerDocument { .. }
            | BootCall::Swagger { .. } => 1,
            BootCall::EnableCors { options } | BootCall::WebSocketAdapter { options } => {
                1 + usize::from(options)
            }
            BootCall::Listen { host, callback } => 2 + usize::from(host) + usize::from(callback),
            BootCall::Set { .. } => 2,
            BootCall::BodyParser {
                mounts, options, ..
            } => 1 + usize::from(mounts) + usize::from(options),
            BootCall::Use { mounts, .. } => 2 + usize::from(mounts),
            BootCall::Helmet { mounts, .. } => 1 + usize::from(mounts),
            BootCall::CookieParser { mounts, secret, .. } => {
                1 + usize::from(mounts) + usize::from(secret)
            }
            BootCall::Next { error } => usize::from(error),
        }
    }
}

/// What `app.get(token)` returns.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum BootstrapProvider {
    /// The provider of class `class` (an index of the graph's classes) in module
    /// `module`.
    Class { module: u32, class: u32 },
    /// The `useValue` provider of module `module` whose value is the graph's value
    /// `value` (a standalone application context, M19).
    Value { module: u32, value: u32 },
    /// The `useFactory` provider of module `module` whose factory is `factory`: what it
    /// made (M19).
    Factory { module: u32, factory: u32 },
    /// No module provides the token: `app.get()` throws Nest's `UnknownElementException`
    /// for `name` when it runs (a standalone application context, M19).
    Missing { name: String },
}

/// What `Logger.overrideLogger()` gets: the `logger` option of `NestFactory.create()`
/// or the argument of `app.useLogger()`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum LoggerSetting {
    /// An array of log levels: `Logger.logLevels`.
    Levels { levels: Vec<LogLevel> },
    /// `false`: no logger at all.
    Disabled,
    /// `new Logger(context)` of `@nestjs/common` ([`Op::UseLogger`] pops the context).
    Logger,
    /// An object of the application, the application's own logger (`app.useLogger(
    /// app.get(AppLogger))`): [`Op::UseLogger`] pops it. Not a `logger` option.
    App,
}

/// A level of Nest's `LogLevel`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LogLevel {
    Verbose,
    Debug,
    Log,
    Warn,
    Error,
    Fatal,
}

/// The host given to `app.listen(port, host)`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Host {
    /// `app.listen(port, '0.0.0.0')`
    Fixed { value: String },
    /// `process.env.NAME`, alone (`default` none) or with `?? 'host'` (`emptyFallsBack`:
    /// `||`). An unset or empty host listens on every interface, as Node does.
    #[serde(rename_all = "camelCase")]
    Env {
        name: String,
        default: Option<String>,
        empty_falls_back: bool,
    },
    /// The second value [`Bootstrap::before_listen`] returns: a string is the host
    /// (an empty one every interface), anything else is ignored, as Node does.
    Value,
}

/// The options of the `cors` middleware (2.8) as Nest mounts it, resolved the way the
/// middleware reads them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Cors {
    /// `None`: a falsy `origin`, which leaves every request alone.
    pub origin: Option<CorsOrigin>,
    /// `Access-Control-Allow-Methods` of a preflight; empty: not sent.
    pub methods: String,
    /// `Access-Control-Allow-Headers` of a preflight (empty: not sent); `None`: the
    /// request's `Access-Control-Request-Headers`, with `Vary`.
    pub allowed_headers: Option<String>,
    /// `Access-Control-Expose-Headers`; empty: not sent.
    pub exposed_headers: String,
    /// `credentials: true`
    pub credentials: bool,
    /// `Access-Control-Max-Age` of a preflight; empty: not sent.
    pub max_age: String,
    /// A preflight goes on to the routes instead of being answered.
    pub preflight_continue: bool,
    /// The status of an answered preflight.
    pub options_success_status: u16,
}

/// The `origin` option of the `cors` middleware.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum CorsOrigin {
    /// `'*'` (the default)
    Any,
    /// Another string: sent as is, with `Vary: Origin`.
    Fixed { value: String },
    /// `true`: the request's origin; an array: the request's origin when it is one of
    /// `values`. With `Vary: Origin`.
    Allowed { values: Option<Vec<String>> },
}

/// `bootstrap().catch(handler)`: the status the handler's `process.exit()` ends the
/// process with (`process.exit(n)`, or `process.exitCode` set before `process.exit()`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StartFailure {
    pub status: u8,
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
    /// The first value [`Bootstrap::before_listen`] returns (`config.get('PORT')`), read
    /// as Node's `server.listen()` reads it once the lifecycle hooks ran.
    Value,
}

/// `app.setGlobalPrefix(prefix, { exclude })`: the normalized prefix, and where Nest
/// mounts its not-found handler for each excluded route. Route paths already carry it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GlobalPrefix {
    pub prefix: String,
    pub excluded: Vec<String>,
    /// The prefix as the application wrote it, when that is not `prefix` (`'api'`):
    /// `@nestjs/platform-express` before 12.0.2 mounts Nest's not-found handler there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub written: Option<String>,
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
    /// The constructor's body: a method without parameters, run once the instance has
    /// its dependencies and its fields' initial values.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub constructor: Option<FuncId>,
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
    /// Global (the `APP_GUARD` providers in module order, then `useGlobalGuards()`),
    /// controller and handler guards, in the order Nest runs them.
    pub guards: Vec<Enhancer>,
    /// Global, controller and handler interceptors, outermost first.
    pub interceptors: Vec<Enhancer>,
    /// In the order of Nest's `ROUTE_ARGS_METADATA` keys: the last parameter first.
    pub params: Vec<Param>,
    pub arity: u32,
    /// Whether the handler has `@Res()`, and how.
    pub response: ResponseMode,
    /// `@Render(view)` (M22): the view whose data the handler returns.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub render: Option<String>,
}

/// An instance of a `@WebSocketGateway()` class (M24).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Gateway {
    /// The instance: its module and its class index.
    pub module: u32,
    pub class: u32,
    pub name: String,
    /// The arguments of the decorator, zero-parameter functions run at startup.
    pub port: Option<FuncId>,
    pub options: Option<FuncId>,
    /// Sets the properties with `@WebSocketServer()` to its argument.
    pub set_server: Option<FuncId>,
    pub after_init: Option<FuncId>,
    pub handle_connection: Option<GatewayHook>,
    pub handle_disconnect: Option<GatewayHook>,
    /// In the order of the methods.
    pub handlers: Vec<MessageHandler>,
}

/// `handleConnection()` or `handleDisconnect()`, with the exception filters around it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GatewayHook {
    pub function: FuncId,
    pub filters: Vec<Filter>,
}

/// A `@SubscribeMessage()` method with everything Nest runs around it: the fields it
/// shares with [`Route`] mean the same.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MessageHandler {
    /// The argument of the decorator, a zero-parameter function run at startup.
    pub message: FuncId,
    pub handler: FuncId,
    pub handler_name: String,
    pub class_metadata: Vec<Metadata>,
    pub handler_metadata: Vec<Metadata>,
    pub guards: Vec<Enhancer>,
    pub interceptors: Vec<Enhancer>,
    pub params: Vec<Param>,
    pub arity: u32,
    /// Those of the class, then those of the method.
    pub filters: Vec<Filter>,
    /// It has a parameter with `@Ack()`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub acknowledges: bool,
}

/// An exception filter: its method `catch` gets the exception and the `ArgumentsHost`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Filter {
    /// The names of the classes in `@Catch()`; empty for any exception.
    pub catches: Vec<String>,
    /// [`Enhancer::Class`] or [`Enhancer::Instance`].
    pub filter: Enhancer,
}

/// The installed `@nestjs/websockets`, `@nestjs/core`, adapter package and `ws`, as
/// switches (`frontend/lib/versions.mjs` `gatewayReleasesOf`): what each means is written
/// at `nest_ultrafast_runtime::gateway::Releases` and `ws::Releases`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GatewayReleases {
    pub plain_parameters: bool,
    pub direct_interceptors: bool,
    pub normalized_paths: bool,
    pub streams_drop_data: bool,
    pub skips_interceptors: bool,
    pub drops_waiting: bool,
    pub answers_426: bool,
    pub clean_refusals: bool,
    pub refused_close_stays_open: bool,
    pub pong_limit: bool,
    pub exact_version: bool,
    pub upgrade_on_426: bool,
    pub allow_on_405: bool,
    pub probes_send_buffer: bool,
    pub cuts_own_ports: bool,
    /// With `IoAdapter`, Nest's default; `None` with `WsAdapter`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub socket_io: Option<SocketIoReleases>,
}

/// `nest_ultrafast_runtime::gateway::SocketIo`
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SocketIoReleases {
    pub strict_payloads: bool,
    pub refuses_nested_paths: bool,
    pub remembers_disconnects: bool,
}

/// How a route treats Express's response object.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ResponseMode {
    /// No `@Res()`: Nest sends what the handler returns.
    Nest,
    /// `@Res({ passthrough: true })`: the handler may set the status, headers and
    /// cookies; Nest sends what it returns.
    Passthrough,
    /// `@Res()`: the handler sends the response; Nest ignores what it returns.
    Owned,
    /// `@Sse()` (M20): Nest streams the events of the Observable the handler returns.
    Sse,
}

/// A method of `@Res()`'s response object ([`Op::Response`]). Values that come from
/// `mime-types` and `statuses` are worked out by the frontend.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "method", rename_all = "camelCase", deny_unknown_fields)]
pub enum ResponseCall {
    /// `res.status(code)`: pops the code.
    Status,
    /// `res.setHeader(name, value)`, `res.set(name, value)`, `res.header(name, value)`
    /// for a name other than `Content-Type`: pops the value.
    SetHeader { name: String },
    /// `res.type(type)`, `res.set('Content-Type', type)`: `value` is the header.
    ContentType { value: String },
    /// `res.cookie(name, value, options)`: pops the value. `ms` is `options.maxAge`;
    /// `before` the attributes up to `Path`, `after` those after `Expires`.
    Cookie {
        name: String,
        ms: Option<f64>,
        before: String,
        after: String,
    },
    /// `res.clearCookie(name, options)`: the whole `Set-Cookie` line.
    AppendCookie { line: String },
    /// `res.json(value)`: pops the value.
    Json,
    /// `res.send(value)` (`arg`) or `res.send()`.
    Send { arg: bool },
    /// `res.end(text)` (`arg`) or `res.end()`.
    End { arg: bool },
    /// `res.redirect(url)` or `res.redirect(status, url)`: pops the URL. `text` is
    /// `statuses.message[status]`.
    Redirect { status: u16, text: String },
    /// `res.sendStatus(status)`: `text` is the body.
    SendStatus { status: u16, text: String },
}

impl ResponseCall {
    /// How many arguments the call pops (after the response object).
    pub fn arity(&self) -> usize {
        match self {
            ResponseCall::ContentType { .. }
            | ResponseCall::AppendCookie { .. }
            | ResponseCall::SendStatus { .. } => 0,
            ResponseCall::Send { arg } | ResponseCall::End { arg } => usize::from(*arg),
            _ => 1,
        }
    }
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
    /// The decorator's `schema` option ([`Program::schemas`] index), which
    /// `StandardSchemaValidationPipe` validates with (`metadata.schema`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub schema: Option<u32>,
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
    /// `@Ip()`: `req.ip` (Express's getter, under the `trust proxy` setting).
    Ip,
    /// `@Req()`: the request object (the one `getRequest()` gives guards).
    Request,
    /// `@Res()`: the response object.
    Response,
    /// `@UploadedFile()`: `req.file`, which multer sets.
    File,
    /// `@UploadedFiles()`: `req.files`.
    Files,
    /// `factory(data, ctx)` of a decorator made with `createParamDecorator()`: a plain
    /// function of two parameters, a value (`data`, which [`Param::data`] holds) and a
    /// [`ParamKind::Context`].
    Custom { function: FuncId },
    /// `@ConnectedSocket()` of a message handler, or its first parameter without
    /// decorators.
    Socket,
    /// `@MessageBody()`, or a property of it.
    Payload { name: Option<String> },
    /// `@Ack()`, or the third argument of a message handler without decorators:
    /// `undefined` with `ws`.
    Acknowledgement,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ParamType {
    Body,
    Query,
    Param,
    Headers,
    /// A decorator made with `createParamDecorator()` (`metadata.type` is `custom`).
    Custom,
    /// `WsParamtype.SOCKET`, `PAYLOAD` and `ACK`.
    Socket,
    Payload,
    Acknowledgement,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Metatype {
    Undefined,
    Global { name: String },
    Dto { index: u32 },
}

/// A guard, interceptor or pipe. Which of the three it is follows from the list it is
/// in ([`Route::guards`], [`Route::interceptors`], [`Param::pipes`]).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Enhancer {
    /// `ParseIntPipe`, `ParseFloatPipe`, `ParseBoolPipe`, `ParseUUIDPipe`
    ParsePipe {
        pipe: ParsePipe,
        options: ParseOptions,
    },
    /// `new ValidationPipe(options)` (or the class)
    #[serde(rename_all = "camelCase")]
    ValidationPipe {
        options: ValidationOptions,
        /// `exceptionFactory`: a plain function of the errors that throws the exception
        /// it is to return.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        exception_factory: Option<FuncId>,
    },
    /// `ClassSerializerInterceptor` with its default options
    ClassSerializer,
    /// `ParseFilePipe` with its options
    ParseFilePipe { options: ParseFileOptions },
    /// `StandardSchemaValidationPipe` (M21) with its options
    StandardSchemaPipe { options: StandardSchemaPipeOptions },
    /// `StandardSchemaSerializerInterceptor` (M21) on one route: its own default schema
    /// and the route's `@SerializeOptions({ schema })` of the handler and the class
    /// ([`Program::schemas`] indices).
    #[serde(rename_all = "camelCase")]
    StandardSchemaSerializer {
        default: Option<u32>,
        handler: Option<u32>,
        class: Option<u32>,
    },
    /// The container's instance of class `class` in module `module` (an injectable of
    /// the module, or the provider of an `APP_*` entry): its method `method`
    /// (`canActivate`, `intercept` or `transform`) gets `args`.
    #[serde(rename_all = "camelCase")]
    Class {
        module: u32,
        class: u32,
        role: Role,
        method: FuncId,
        args: Vec<EnhancerArg>,
    },
    /// `new X()`: [`Program::instances`]`[instance]`, with its method `method`.
    Instance {
        instance: u32,
        method: FuncId,
        args: Vec<EnhancerArg>,
    },
    /// An enhancer class of a package (`CacheInterceptor`): the container's instance
    /// of package class `class` (a graph index) in module `module`, which the package
    /// turns into the enhancer.
    Package {
        package: u32,
        name: String,
        module: u32,
        class: u32,
        role: Role,
    },
}

/// How Nest keeps an enhancer class's instance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Role {
    /// Named by `@UseGuards()` and the like, or `app.useGlobal*()`: one instance per
    /// module in `module.injectables`.
    Injectable,
    /// `{ provide: APP_GUARD, useClass }`
    Enhancer,
}

/// An argument an enhancer's method gets: the lowering decides it from the method's
/// parameters, the backends only pass it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EnhancerArg {
    /// The `ExecutionContext` (a [`ParamKind::Context`] parameter).
    Context,
    /// The `CallHandler` (a [`ParamKind::CallHandler`] parameter).
    Next,
    /// A pipe's value.
    Value,
    /// A pipe's `ArgumentMetadata`, as the object `{ type, data }`.
    Metadata,
    Undefined,
}

/// `new StandardSchemaValidationPipe({ ... })` with the defaults filled in: the status of
/// `errorHttpStatusCode` and its `HttpErrorByCode` class's default description, and
/// `maxErrorMessagesLength` (`None`: `Infinity`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StandardSchemaPipeOptions {
    pub transform: bool,
    pub validate_custom_decorators: bool,
    pub status: u16,
    pub error: String,
    pub max_error_messages_length: Option<f64>,
}

/// A zod or valibot schema read from its top-level initializer (M21).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Schema {
    /// The `const` it is (for comments).
    pub name: String,
    pub source: Source,
    pub tree: SchemaTree,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "package", rename_all = "camelCase", deny_unknown_fields)]
pub enum SchemaTree {
    Zod { root: ZodSchema },
    Valibot { root: ValibotSchema },
}

/// A zod 4 schema (`nest_ultrafast_runtime::packages::zod::Schema`). Object keys are in
/// JavaScript's property order (array indices first).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum ZodSchema {
    String {
        checks: Vec<ZodCheck>,
    },
    Number {
        checks: Vec<ZodCheck>,
    },
    Boolean,
    Object {
        shape: Vec<ZodEntry>,
    },
    Array {
        element: Box<ZodSchema>,
        checks: Vec<ZodCheck>,
    },
    Enum {
        values: Vec<String>,
    },
    Literal {
        value: ZodLiteral,
    },
    Optional {
        inner: Box<ZodSchema>,
    },
    Nullable {
        inner: Box<ZodSchema>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ZodEntry {
    pub key: String,
    pub schema: ZodSchema,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum ZodCheck {
    Int,
    Gte { value: f64 },
    Lte { value: f64 },
    MinLength { value: f64 },
    MaxLength { value: f64 },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum ZodLiteral {
    String { value: String },
    Number { value: f64 },
    Bool { value: bool },
    Null,
}

/// A valibot 1 schema (`nest_ultrafast_runtime::packages::valibot::Schema`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ValibotEntry {
    pub key: String,
    pub schema: ValibotSchema,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum ValibotAction {
    /// `v.transform(fn)`: `fn` is a one-parameter function of the application.
    Transform { function: FuncId },
}

/// `new ValidationPipe({ ... })`: what the application gave (`None`: not given).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ValidationOptions {
    pub transform: bool,
    pub disable_error_messages: bool,
    pub whitelist: Option<bool>,
    pub forbid_non_whitelisted: Option<bool>,
    pub forbid_unknown_values: Option<bool>,
    pub skip_missing_properties: Option<bool>,
    pub stop_at_first_error: Option<bool>,
    pub validate_custom_decorators: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ParsePipe {
    Int,
    Float,
    Bool,
    Uuid,
}

/// `new ParseIntPipe({ ... })` and the like: the exception a failure throws (the
/// status of `errorHttpStatusCode` and the default description of the exception class
/// `HttpErrorByCode` maps it to), `optional`, and `ParseUUIDPipe`'s `version` (`None`
/// when not given).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ParseOptions {
    pub status: u16,
    pub error: String,
    pub optional: bool,
    pub version: Option<String>,
}

/// `ParseFilePipe`'s options: `status` and `error` as `HttpErrorByCode` maps
/// `errorHttpStatusCode`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ParseFileOptions {
    pub status: u16,
    pub error: String,
    pub file_is_required: bool,
    pub validators: Vec<FileValidator>,
    /// @nestjs/common 12.7.0 or later.
    pub from_12_7_0: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum FileValidator {
    #[serde(rename_all = "camelCase")]
    MaxSize {
        max_size: f64,
        message: Option<String>,
        error_message: Option<String>,
    },
    #[serde(rename_all = "camelCase")]
    FileType {
        file_type: String,
        regexp: bool,
        error_message: Option<String>,
        skip_magic_numbers_validation: bool,
        fallback_to_mimetype: bool,
        override_mime_type: bool,
    },
}

impl Default for ParseOptions {
    fn default() -> Self {
        ParseOptions {
            status: 400,
            error: "Bad Request".to_owned(),
            optional: false,
            version: None,
        }
    }
}

/// A class with class-validator rules.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Dto {
    pub name: String,
    /// What `console.log` prints for the class, when its declaration alone says that.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub printed: Option<String>,
    /// `new Dto()` defines every field (as `undefined`) first.
    pub define_fields: bool,
    /// The fields in declaration order; those without rules are only defined.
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
    /// What each parameter is, when one is not a JavaScript value (empty: all are). An
    /// `ExecutionContext` or `CallHandler` parameter still has its slot (holding
    /// `undefined`); [`Op::ContextRequest`], [`Op::Handle`] and the like name it by
    /// that slot.
    pub param_kinds: Vec<ParamKind>,
    pub locals: u32,
    /// Returns a promise at once and runs up to its first `await`.
    #[serde(rename = "async")]
    pub is_async: bool,
    /// The class whose instance is `this`, if any.
    pub class: Option<u32>,
    /// The entity whose instance (a JavaScript object) is `this` ([`Op::This`]): its
    /// constructor, a getter, a transform.
    pub entity: Option<u32>,
    pub code: Vec<Op>,
    /// Arrow functions of the body ([`Op::Iterate`], [`Op::CallClosure`]).
    pub closures: Vec<Closure>,
}

/// What a parameter of a method is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ParamKind {
    Value,
    /// `ExecutionContext`
    Context,
    /// `CallHandler`
    CallHandler,
}

/// An arrow function. It runs on its function's slots (a JavaScript closure sees the
/// enclosing variables themselves, not copies) and never outlives the call that runs
/// it, so it needs no environment of its own. Its own parameters are slots too. The
/// one exception is an RxJS operator's callback ([`Op::RxPipe`]), which runs after
/// the function returned: it runs on a copy of the slots taken when the operator is
/// made, which is the same thing because the frontend lets it read only locals that
/// are never assigned again. (The native backend copies exactly the slots the closure
/// reads that live outside it into a `move` closure; it finds them from the slots the
/// closure's code names, so they are not listed here.)
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Closure {
    pub params: Vec<u32>,
    pub code: Vec<Op>,
    /// An `async` arrow function: calling it returns a promise at once and runs its
    /// code up to the first `await`, which only its code may contain. Only an
    /// [`Op::Function`] names one.
    #[serde(rename = "async", default, skip_serializing_if = "std::ops::Not::not")]
    pub is_async: bool,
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
    /// Pushes [`Program::scope`]`[index]`'s value.
    LoadScope {
        index: u32,
    },
    /// Pops a value into [`Program::scope`]`[index]` (a static field's assignment).
    StoreScope {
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
    /// `object.key` where `key` is also a property of the built-in `prototypes` (not of
    /// `Object.prototype`): a plain object's own property or `undefined`, a refusal where
    /// V8 would answer the inherited function. Pops the object.
    GetChecked {
        key: String,
        prototypes: Vec<Prototype>,
    },
    /// `array[index]` with a number `index` (the TypeScript types say so): pops the
    /// index, then the array.
    GetIndex,
    /// `object.key = value`: pops the value, then the object.
    Set {
        key: String,
    },
    /// `array[index] = value` with a number `index` (the TypeScript types say so): pops
    /// the value, the index, then the array.
    SetIndex,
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
    /// A function without `this` (a top-level function of the application): `argc`
    /// arguments, padded or cut like [`Op::Call`]'s.
    CallFunction {
        function: FuncId,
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
    /// `value.method(args)` by name on a value: pops `argc` arguments, then the value. A
    /// factory's parameter holding the instance `inject` gave it (`config.get('X')`).
    /// `callee` is the source text, for V8's message.
    CallValue {
        method: String,
        callee: String,
        argc: u32,
    },
    /// A function of a package's runtime support (`passport.authenticate`), which code
    /// the frontend wrote for a package's base class calls: pops `argc` arguments
    /// (`nest_ultrafast_runtime::packages::call`).
    Package {
        function: String,
        argc: u32,
    },
    /// A JavaScript built-in ([`BUILTINS`]: `String.prototype.trim`, `Math.max`), run by
    /// `nest_ultrafast_runtime::js::builtins::call` in both backends: pops `argc`
    /// arguments, then the receiver when `this` (a prototype method, whose receiver an
    /// [`Op::MethodOf`] checked before the arguments ran). `prototypes` are the built-in
    /// prototypes with a property of the method's name, `callee` the source text (V8's
    /// `x is not a function`).
    Builtin {
        builtin: String,
        this: bool,
        argc: u32,
        callee: String,
        prototypes: Vec<Prototype>,
        /// Closures of the function passed as its function arguments, in order
        /// (`map.forEach(callback)`): the built-in calls them synchronously.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        closures: Vec<u32>,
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
    /// Pushes closure `closure` as a function value (a JavaScript function object) that
    /// a package's runtime support calls later (Prisma's `$transaction(callback)`). It
    /// runs on a copy of the slots taken now, with its own parameters bound per call:
    /// the frontend lets it read only slots that are never assigned again and assign
    /// none outside itself, so the copy shows what JavaScript's shared variables would.
    Function {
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
    /// `this` of an entity's code: the instance.
    This,
    /// `new Entity(args)` of [`Program::entities`]`[entity]`: pops `argc` arguments.
    New {
        entity: u32,
        argc: u32,
    },
    /// `this.key = value` of a field with `useDefineForClassFields` (an own property,
    /// whatever the class's getters): pops the value, then the object.
    Define {
        key: String,
    },
    /// `context.switchToHttp().getRequest()` of the `ExecutionContext` parameter in
    /// slot `param`.
    ContextRequest {
        param: u32,
    },
    /// `context.switchToHttp().getResponse().statusCode` of the `ExecutionContext`
    /// parameter in slot `param`: the status the response has now (Nest sets the
    /// route's after the guards; `res.status()` and a sent response change it).
    ContextStatus {
        param: u32,
    },
    /// `context.getType()`, or `context.switchToWs()`'s `getClient()`, `getData()` or
    /// `getPattern()`, of the `ExecutionContext` or `ArgumentsHost` parameter in slot
    /// `param`.
    ContextMessage {
        param: u32,
        part: MessagePart,
    },
    /// `super.catch(exception, host)` of an exception filter that extends
    /// `BaseWsExceptionFilter`: pops the exception, pushes `undefined`.
    BaseWsFilter {
        param: u32,
    },
    /// `context.getClass().name` or `context.getHandler().name`
    ContextName {
        param: u32,
        target: ReflectTarget,
    },
    /// `this.reflector.get(key, ...)`, `getAllAndOverride` or `getAllAndMerge` with the
    /// handler and the class of the context in slot `param`. `key` is the metadata's
    /// key as [`Metadata::key`] has it.
    Reflect {
        param: u32,
        method: ReflectMethod,
        key: String,
        targets: Vec<ReflectTarget>,
    },
    /// `request.query` (Express's getter): pops the request.
    RequestQuery,
    /// `request.path` (Express's getter): pops the request.
    RequestPath,
    /// A method of `@Res()`'s response object: pops the object, then the call's
    /// arguments ([`ResponseCall::arity`]); pushes what it returns.
    Response {
        call: ResponseCall,
    },
    /// `next.handle()` of the `CallHandler` parameter in slot `param`.
    Handle {
        param: u32,
    },
    /// `source.pipe(map(...), tap(...), filter(...), take(n))`: pops the count of each
    /// `take` (last first), then the source. `callee` is the source text of
    /// `source.pipe`, for V8's message.
    RxPipe {
        callee: String,
        operators: Vec<RxOperator>,
    },
    /// An Observable of RxJS an `@Sse()` handler returns (M20): `interval(ms)`,
    /// `timer(ms)`, `of(...values)`, `from(value)` or `EMPTY`; pops `argc` arguments.
    RxSource {
        source: RxSourceKind,
        argc: u32,
    },
    /// `provider.method(args)` on what `app.get()` returned in `bootstrap()`
    /// ([`Bootstrap::providers`]`[provider]`), by name. `callee` is the source text,
    /// for V8's message.
    CallProvider {
        provider: u32,
        method: String,
        callee: String,
        argc: u32,
    },
    /// `app.useLogger(logger)`: `Logger.overrideLogger()`, then the buffered lines
    /// (with `bufferLogs`). [`LoggerSetting::Logger`] pops the logger's context.
    UseLogger {
        setting: LoggerSetting,
    },
    /// `app.flushLogs()`: the buffered lines.
    FlushLogs,
    /// `NestFactory.create()` or a method of the application in bootstrap code read as
    /// application code ([`Bootstrap::entry`]).
    Boot {
        call: BootCall,
    },
    /// Runs `body` again and again, then `next` after each run of it (a `for` loop's
    /// update, a `do...while` loop's test). [`Op::Break`] leaves it, [`Op::Continue`]
    /// ends the current run of `body` and goes on with `next`.
    Loop {
        body: Vec<Op>,
        next: Vec<Op>,
    },
    /// A block that [`Op::Break`] can leave (a `switch`).
    Block {
        body: Vec<Op>,
    },
    /// Leaves the enclosing [`Op::Loop`] or [`Op::Block`] `depth` levels out (0: the
    /// innermost; other blocks do not count).
    Break {
        depth: u32,
    },
    /// Ends the current run of the body of the [`Op::Loop`] `depth` levels out (counted
    /// like [`Op::Break`]'s), which goes on with its `next`.
    Continue {
        depth: u32,
    },
    /// `value == null`: pops the value.
    IsNullish,
    /// `typeof value`: pops the value.
    TypeOf,
    /// `value instanceof X`: pops the value.
    InstanceOf {
        class: InstanceClass,
    },
    /// What `for...of`, a spread or an array pattern iterates: pops the value and pushes
    /// an array of its elements (the array itself, read live as its iterator reads it;
    /// a string's code points). Anything else throws a `TypeError`: `message`, or
    /// V8's message naming the value's type when `None`.
    Iterable {
        message: Option<String>,
    },
    /// `array[index]`: pops the index (a number), then the array. Of an iterator (a
    /// `Map`'s, a `Set`'s), its next value: the index is ignored.
    Element,
    /// Whether [`Op::Iterable`]'s result has an element at `index` (an array's length
    /// read now; an iterator's next live entry, not taken): pops the index, then the
    /// iterable, pushes a boolean (`for...of`).
    HasNext,
    /// `array.slice(start)`: pops the array, pushes a new one (a rest element, or the
    /// copy a spread makes when it is reached).
    RestFrom {
        start: u32,
    },
    /// Pops `count` arrays and pushes one with all their elements, in order.
    Concat {
        count: u32,
    },
    /// An object pattern's `...rest`: pops the value and pushes a new object with its
    /// own enumerable properties except `excluded`.
    ObjectRest {
        excluded: Vec<String>,
    },
    /// An object pattern's check before it reads anything: the value on the top of the
    /// stack (left there) must not be `null` or `undefined`. V8's `TypeError` names
    /// `property` (the pattern's first one) and the value as `text` (the source of the
    /// destructured expression; `None`: a parameter, named by its value).
    Coercible {
        property: Option<String>,
        text: Option<String>,
    },
    /// `try { body } catch (binding) { handler } finally { finalizer }`. An error `body`
    /// throws (one the application could catch in Node: not a refusal of the runtime)
    /// goes to `catch` with the caught value in `catch.slot`; `finally` then runs
    /// whatever ended the blocks before it (their end, a `return`, a jump out of them
    /// or an error), and a `return`, a jump or an error of its own replaces that.
    /// [`Op::Break`] and [`Op::Continue`] in these blocks count the blocks outside the
    /// `try` as if it were not there.
    Try {
        body: Vec<Op>,
        catch: Option<Catch>,
        finally: Option<Vec<Op>>,
    },
    /// `throw value` of a caught error: pops it and throws it again.
    Throw,
    /// `throw new Error(message)` (or `TypeError`, `RangeError`): pops the message if
    /// `message`.
    ThrowNew {
        class: String,
        message: bool,
    },
    /// A read of a caught error: pops it.
    Caught {
        read: CaughtRead,
    },
}

/// The `catch` block of [`Op::Try`]: `slot` holds the caught value (`None`: `catch {`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Catch {
    pub slot: Option<u32>,
    pub body: Vec<Op>,
}

/// What [`Op::Caught`] reads of a caught error: the text only where the runtime
/// reproduces it exactly (else a refusal at run time).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CaughtRead {
    /// `e.getStatus()`
    Status,
    /// `e.getResponse()`
    Response,
    /// `e.message`
    Message,
    /// `e.name`
    Name,
    /// `String(e)`, `` `${e}` ``, `e.toString()`
    String,
    /// `e.stack` as an argument of a `Logger` line
    Stack,
}

/// What `instanceof` checks against.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum InstanceClass {
    /// A class of the application and every class of the application that extends it,
    /// by name (the frontend makes sure no other class of the application has one of
    /// them): the prototype chain of an entity created with `new` or a DTO that
    /// `ValidationPipe` built.
    Named { names: Vec<String> },
    /// `Array`
    Array,
    /// `Error`, `TypeError`, `RangeError` or an HttpException class of `@nestjs/common`:
    /// true for a caught error of that class or a subclass.
    Error { name: String },
    /// A built-in class whose instances the runtime marks: `Date`.
    Builtin { name: String },
}

/// What [`Op::ContextMessage`] reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MessagePart {
    /// `context.getType()`: `'http'` or `'ws'`.
    Type,
    Client,
    Data,
    Pattern,
    /// `context.getArgs()`, on a route too.
    Args,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ReflectTarget {
    Handler,
    Class,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ReflectMethod {
    Get,
    GetAllAndOverride,
    GetAllAndMerge,
}

/// `map(callback)`, `tap(callback)` or `filter(callback)`: closure `closure` of the
/// function gets the value and its index; `take(count)` has none (its count is on the
/// stack, [`Op::RxPipe`]).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RxOperator {
    pub kind: RxOperatorKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub closure: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RxOperatorKind {
    Map,
    Tap,
    Filter,
    Take,
}

/// The sources of RxJS an `@Sse()` handler may return ([`Op::RxSource`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RxSourceKind {
    Interval,
    Timer,
    Of,
    From,
    Empty,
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
    /// `process.env[name]`: the variable as a string, or `undefined`.
    ProcessEnv,
    /// A line of `@nestjs/common`'s `Logger`: `logger.log(...)` of a `new
    /// Logger(context)` (`instance`: the first value is the context, then the call's
    /// arguments) or the static `Logger.log(...)` (the arguments only). `timestamp`:
    /// the `Logger` was made with `{ timestamp: true }`.
    #[serde(rename_all = "camelCase")]
    Log {
        level: LogLevel,
        instance: bool,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        timestamp: bool,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Receiver {
    This,
    Dep { index: u32 },
}

/// A built-in prototype other than `Object.prototype` ([`Op::GetChecked`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Prototype {
    String,
    Array,
    Number,
    Boolean,
    Promise,
    Object,
}

/// Every JavaScript built-in [`Op::Builtin`] can name: the ids of the frontend's registry
/// (`frontend/lib/builtins.mjs`) that the runtime implements. A prototype method's id
/// has `.prototype.` in it and takes a receiver; every other id takes none.
pub const BUILTINS: &[&str] = &[
    "String.prototype.at",
    "String.prototype.charAt",
    "String.prototype.charCodeAt",
    "String.prototype.codePointAt",
    "String.prototype.concat",
    "String.prototype.endsWith",
    "String.prototype.includes",
    "String.prototype.indexOf",
    "String.prototype.lastIndexOf",
    "String.prototype.padEnd",
    "String.prototype.padStart",
    "String.prototype.repeat",
    "String.prototype.replace",
    "String.prototype.replaceAll",
    "String.prototype.slice",
    "String.prototype.split",
    "String.prototype.startsWith",
    "String.prototype.substr",
    "String.prototype.substring",
    "String.prototype.toLowerCase",
    "String.prototype.toString",
    "String.prototype.toUpperCase",
    "String.prototype.trim",
    "String.prototype.trimEnd",
    "String.prototype.trimStart",
    "String.prototype.valueOf",
    "Number.prototype.toFixed",
    "Number.prototype.toPrecision",
    "Number.prototype.toString",
    "Number.prototype.valueOf",
    "Boolean.prototype.toString",
    "Boolean.prototype.valueOf",
    "Number.isFinite",
    "Number.isInteger",
    "Number.isNaN",
    "Number.isSafeInteger",
    "Number.parseFloat",
    "Math.abs",
    "Math.ceil",
    "Math.floor",
    "Math.max",
    "Math.min",
    "Math.random",
    "Math.round",
    "Math.sign",
    "Math.sqrt",
    "Math.trunc",
    "Array.isArray",
    "Array.from",
    "Array.prototype.at",
    "Array.prototype.concat",
    "Array.prototype.every",
    "Array.prototype.fill",
    "Array.prototype.findLast",
    "Array.prototype.findLastIndex",
    "Array.prototype.flat",
    "Array.prototype.flatMap",
    "Array.prototype.forEach",
    "Array.prototype.includes",
    "Array.prototype.indexOf",
    "Array.prototype.join",
    "Array.prototype.lastIndexOf",
    "Array.prototype.pop",
    "Array.prototype.reduce",
    "Array.prototype.reduceRight",
    "Array.prototype.reverse",
    "Array.prototype.shift",
    "Array.prototype.slice",
    "Array.prototype.sort",
    "Array.prototype.splice",
    "Array.prototype.toReversed",
    "Array.prototype.toSorted",
    "Array.prototype.unshift",
    "Object.entries",
    "Object.fromEntries",
    "Object.hasOwn",
    "Object.keys",
    "Object.values",
    "JSON.parse",
    "JSON.stringify",
    "new Map",
    "new Set",
    "Map.prototype.clear",
    "Map.prototype.delete",
    "Map.prototype.entries",
    "Map.prototype.forEach",
    "Map.prototype.get",
    "Map.prototype.has",
    "Map.prototype.keys",
    "Map.prototype.set",
    "Map.prototype.values",
    "Set.prototype.add",
    "Set.prototype.clear",
    "Set.prototype.delete",
    "Set.prototype.entries",
    "Set.prototype.forEach",
    "Set.prototype.has",
    "Set.prototype.keys",
    "Set.prototype.values",
    "Iterator.prototype.next",
    "new Date",
    "Date.UTC",
    "Date.parse",
    "Date.prototype.getDate",
    "Date.prototype.getDay",
    "Date.prototype.getFullYear",
    "Date.prototype.getHours",
    "Date.prototype.getMilliseconds",
    "Date.prototype.getMinutes",
    "Date.prototype.getMonth",
    "Date.prototype.getSeconds",
    "Date.prototype.getTime",
    "Date.prototype.getTimezoneOffset",
    "Date.prototype.getUTCDate",
    "Date.prototype.getUTCDay",
    "Date.prototype.getUTCFullYear",
    "Date.prototype.getUTCHours",
    "Date.prototype.getUTCMilliseconds",
    "Date.prototype.getUTCMinutes",
    "Date.prototype.getUTCMonth",
    "Date.prototype.getUTCSeconds",
    "Date.prototype.setDate",
    "Date.prototype.setFullYear",
    "Date.prototype.setHours",
    "Date.prototype.setMilliseconds",
    "Date.prototype.setMinutes",
    "Date.prototype.setMonth",
    "Date.prototype.setSeconds",
    "Date.prototype.setTime",
    "Date.prototype.setUTCDate",
    "Date.prototype.setUTCFullYear",
    "Date.prototype.setUTCHours",
    "Date.prototype.setUTCMilliseconds",
    "Date.prototype.setUTCMinutes",
    "Date.prototype.setUTCMonth",
    "Date.prototype.setUTCSeconds",
    "Date.prototype.toDateString",
    "Date.prototype.toISOString",
    "Date.prototype.toJSON",
    "Date.prototype.toString",
    "Date.prototype.toTimeString",
    "Date.prototype.toUTCString",
    "Date.prototype.valueOf",
    "Boolean",
    "class",
    "decodeURIComponent",
    "encodeURIComponent",
    "isFinite",
    "parseFloat",
    "crypto.createHash",
    "crypto.createHmac",
    "crypto.randomBytes",
    "crypto.timingSafeEqual",
    "Hash.prototype.update",
    "Hash.prototype.digest",
    "Hmac.prototype.update",
    "Hmac.prototype.digest",
    "Buffer.from",
    "Buffer.alloc",
    "Buffer.concat",
    "Buffer.byteLength",
    "Buffer.isBuffer",
    "Buffer.prototype.toString",
    "Buffer.prototype.toJSON",
    "Buffer.prototype.equals",
    "Buffer.prototype.subarray",
    "Buffer.prototype.slice",
    "Buffer.prototype.readUInt8",
    "Buffer.prototype.readUInt16LE",
    "Buffer.prototype.readUInt16BE",
    "Buffer.prototype.readUInt32LE",
    "Buffer.prototype.readUInt32BE",
    "Buffer.prototype.readUint8",
    "Buffer.prototype.readUint16LE",
    "Buffer.prototype.readUint16BE",
    "Buffer.prototype.readUint32LE",
    "Buffer.prototype.readUint32BE",
    "Buffer.prototype.readInt8",
    "Buffer.prototype.readInt16LE",
    "Buffer.prototype.readInt16BE",
    "Buffer.prototype.readInt32LE",
    "Buffer.prototype.readInt32BE",
    "fs.readFileSync",
    "module.path",
    "path.basename",
    "path.dirname",
    "path.extname",
    "path.isAbsolute",
    "path.join",
    "path.normalize",
    "path.relative",
    "path.resolve",
    "process.cwd",
    "new URL",
    "URL.canParse",
    "URL.prototype.toString",
    "URL.prototype.toJSON",
    "new URLSearchParams",
    "URLSearchParams.prototype.append",
    "URLSearchParams.prototype.delete",
    "URLSearchParams.prototype.get",
    "URLSearchParams.prototype.getAll",
    "URLSearchParams.prototype.has",
    "URLSearchParams.prototype.set",
    "URLSearchParams.prototype.toString",
    "Promise.allSettled",
    "Promise.race",
    "setTimeout",
    "setInterval",
    "clearTimeout",
    "clearInterval",
    "Timeout.prototype.close",
    "Timeout.prototype.hasRef",
    "Timeout.prototype.ref",
    "Timeout.prototype.refresh",
    "Timeout.prototype.unref",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ArrayMethod {
    Find,
    FindIndex,
    Filter,
    Map,
    Some,
}

/// The program as the bytes of a payload: its JSON, then, when it has a
/// [`Program::blob`], a NUL byte and the blob (JSON text never holds a raw NUL byte).
pub fn encode(program: &Program) -> Vec<u8> {
    let mut bytes = serde_json::to_vec(program).expect("a program always serializes");
    if !program.blob.is_empty() {
        bytes.push(0);
        bytes.extend_from_slice(&program.blob);
    }
    bytes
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
    let (bytes, blob) = match bytes.iter().position(|&byte| byte == 0) {
        Some(at) => (&bytes[..at], &bytes[at + 1..]),
        None => (bytes, &[][..]),
    };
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
    let mut program: Program =
        serde_json::from_slice(bytes).map_err(|error| DecodeError::Invalid(error.to_string()))?;
    program.blob = blob.to_vec();
    verify(&program).map_err(DecodeError::Invalid)?;
    Ok(program)
}

#[cfg(test)]
mod tests;
