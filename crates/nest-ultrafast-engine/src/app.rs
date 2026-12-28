//! Builds the runtime's application from a [`lir::Program`]: the container's graph and
//! code, the controllers, the routes and the bootstrap settings, with every piece of
//! application code a call into the [`Vm`].
//!
//! It is the engine's counterpart of the native backend's `main()`: the same runtime
//! types, assembled at startup from data instead of at build time from Rust source.

use std::{process::ExitCode, sync::Arc};

use nest_ultrafast_lir as lir;
use nest_ultrafast_runtime::{
    App, Host, Method, Port, Request, Route, Thrown, Value, boot, cors,
    di::{self, ClassDef, Code, Container, Dep, Entry, Export, Factory, Graph, ModuleDef},
    gateway, js, log,
    pipeline::{
        self, ArgumentMetadata, Handler, Metadata, Metatype, ParamSpec, ParamType, RouteInfo,
    },
    pipes, response, serializer, standard_schema,
    validation::{self, Dto, Rule},
};

use crate::{
    packages::{self, InstanceOf, Kind},
    vm::{Call, Instance, Vm},
};

/// Starts the application and serves until the process is stopped, like the
/// `bootstrap()` of the native backend's `main()`.
pub fn run(program: &'static lir::Program) -> ExitCode {
    // The installed Nest's releases, before anything of the application runs.
    nest_ultrafast_runtime::releases::set(releases(&program.bootstrap.releases));
    if program.bootstrap.no_abort_on_error {
        boot::abort_on_error(false);
    }
    if program.bootstrap.force_close_connections {
        nest_ultrafast_runtime::force_close_connections();
    }
    if let Some(entry) = program.bootstrap.entry {
        return run_entry(program, entry);
    }
    match build(program) {
        Ok(app) => app.run(),
        // A throw while the files load: Node's uncaught exception, before `bootstrap()`
        // runs and its `.catch()` handler is attached.
        Err(NotStarted::Loading(message)) => {
            eprintln!("nest-ultrafast: {message}");
            ExitCode::FAILURE
        }
        Err(NotStarted::Failed(message)) => {
            eprintln!("nest-ultrafast: {message}");
            // `bootstrap()` rejects: status 1, or what its `.catch()` handler sets, after
            // the handler's `Logger` lines.
            nest_ultrafast_runtime::failed_start();
            program
                .bootstrap
                .start_failure
                .map_or(ExitCode::FAILURE, |failure| ExitCode::from(failure.status))
        }
        // Its lines are written: no other line, no `.catch()` handler.
        Err(NotStarted::Ended { status, .. }) => ExitCode::from(status),
    }
}

/// The runtime's record of the installed Nest's releases ([`lir::Releases`]).
pub fn releases(releases: &lir::Releases) -> nest_ultrafast_runtime::releases::Releases {
    nest_ultrafast_runtime::releases::Releases {
        prefix_not_found: releases.prefix_not_found,
        excluded_not_found: releases.excluded_not_found,
        builtin_error_code: releases.builtin_error_code,
        uuid_v3_variant: releases.uuid_v3_variant,
        uuid_all: releases.uuid_all,
        console_logger_1211: releases.console_logger_1211,
        logger_args: releases.logger_args,
        strip_falsy_constructor: releases.strip_falsy_constructor,
        express_53: releases.express_53,
        property_hierarchy: releases.property_hierarchy,
        flush_on_init_failure: releases.flush_on_init_failure,
        listen_flush: releases.listen_flush,
        filter_error_code: releases.filter_error_code,
        json_content_type: releases.json_content_type,
        object_body_warning: releases.object_body_warning,
        sse_message_copy: releases.sse_message_copy,
        sse_error_event: releases.sse_error_event,
        schema_path_keys: releases.schema_path_keys,
        schema_messages_cut: releases.schema_messages_cut,
        schema_items_in_turn: releases.schema_items_in_turn,
        render_copies: releases.render_copies,
        to_html_checked: releases.to_html_checked,
        view_settings_checked: releases.view_settings_checked,
        closes_on_shutdown: releases.closes_on_shutdown,
    }
}

/// The runtime's record of the gateways' packages ([`lir::GatewayReleases`]).
fn gateway_releases(releases: &lir::GatewayReleases) -> gateway::Releases {
    gateway::Releases {
        plain_parameters: releases.plain_parameters,
        direct_interceptors: releases.direct_interceptors,
        normalized_paths: releases.normalized_paths,
        streams_drop_data: releases.streams_drop_data,
        skips_interceptors: releases.skips_interceptors,
        drops_waiting: releases.drops_waiting,
        ws: nest_ultrafast_runtime::ws::Releases {
            answers_426: releases.answers_426,
            clean_refusals: releases.clean_refusals,
            refused_close_stays_open: releases.refused_close_stays_open,
            pong_limit: releases.pong_limit,
            exact_version: releases.exact_version,
            upgrade_on_426: releases.upgrade_on_426,
            allow_on_405: releases.allow_on_405,
            probes_send_buffer: releases.probes_send_buffer,
            cuts_own_ports: releases.cuts_own_ports,
        },
        socket_io: releases.socket_io.map(|releases| gateway::SocketIo {
            strict_payloads: releases.strict_payloads,
            refuses_nested_paths: releases.refuses_nested_paths,
            remembers_disconnects: releases.remembers_disconnects,
        }),
    }
}

/// Why [`build`] gave no application.
#[derive(Debug)]
pub enum NotStarted {
    /// The start failed with this line: then the `.catch()` handler's lines and status.
    Failed(String),
    /// The application's files threw while they loaded (module-level code, a `new X()`
    /// of a decorator, a dynamic module's argument), before `bootstrap()` ran: status 1
    /// whatever its `.catch()` handler would set, which is not attached yet.
    Loading(String),
    /// Nest's `ExceptionsZone` ended the process with `status` (its teardown,
    /// `process.exit(1)`), its lines written (the binary's line about `message`, then
    /// the lines `bufferLogs` kept): the process exits with it, and nothing else runs.
    Ended { status: u8, message: String },
}

impl From<String> for NotStarted {
    fn from(message: String) -> Self {
        NotStarted::Failed(message)
    }
}

/// The bootstrap read as application code ([`lir::Bootstrap::entry`]): the entry
/// function runs, and its `NestFactory.create()` and `app.listen()` create the container
/// and build the routes when it calls them ([`nest_ultrafast_runtime::boot`]).
fn run_entry(program: &'static lir::Program, entry: lir::FuncId) -> ExitCode {
    let (vm, instances) = match prelude(program) {
        Ok(started) => started,
        Err(NotStarted::Loading(message) | NotStarted::Ended { message, .. }) => {
            eprintln!("nest-ultrafast: {message}");
            return ExitCode::FAILURE;
        }
        Err(NotStarted::Failed(message)) => {
            eprintln!("nest-ultrafast: {message}");
            return program
                .bootstrap
                .start_failure
                .map_or(ExitCode::FAILURE, |failure| ExitCode::from(failure.status));
        }
    };
    let bootstrap = &program.bootstrap;
    if !bootstrap.route_lines.is_empty() {
        log::set_route_lines(
            bootstrap
                .route_lines
                .iter()
                .map(|line| (line.context.clone(), line.message.clone()))
                .collect(),
        );
    }
    let instances = Arc::new(instances);
    boot::plan(boot::Plan {
        gateways: program.gateway_releases.as_ref().map(|releases| {
            let instances = Arc::clone(&instances);
            Box::new(move |container: &Container| {
                let enhancers = Enhancers::new(program, vm, container, &instances);
                let gateways = program.gateways.iter();
                let made = gateways.map(|gateway| enhancers.gateway(gateway));
                let made = made.collect::<Result<Vec<_>, _>>().map_err(Thrown::error)?;
                Ok((made, gateway_releases(releases)))
            }) as boot::Gateways
        }),
        create: Box::new(move || {
            let container = Container::create(&graph(&program.graph), code(vm)?)?;
            let providers = bootstrap
                .providers
                .iter()
                .map(|p| provided(&container, p))
                .collect();
            Ok((container, providers))
        }),
        routes: Box::new(move |container| {
            let app = routes(program, vm, container, &instances, App::new(Port::fixed(0)))?;
            Ok(match &bootstrap.global_prefix {
                Some(prefix) => {
                    let excluded: Vec<&str> = prefix.excluded.iter().map(String::as_str).collect();
                    let written = prefix.written.as_deref().unwrap_or(&prefix.prefix);
                    app.global_prefix_written(written, &prefix.prefix, &excluded)
                }
                None => app,
            })
        }),
        logger: bootstrap.logger.as_ref().map(setting),
        buffer_logs: bootstrap.buffer_logs,
        sites: bootstrap
            .sites
            .iter()
            .map(|site| (site.call.as_str(), site.at.as_str()))
            .collect(),
        shutdown_signals: bootstrap
            .shutdown_signals
            .as_ref()
            .map(|signals| signals.iter().map(String::as_str).collect()),
        start_failure: bootstrap.start_failure.map(|failure| failure.status),
        raw_body: bootstrap.raw_body,
        body_parser: !bootstrap.no_body_parser,
        static_assets: bootstrap
            .static_assets
            .iter()
            .map(|options| crate::packages::serve_static::options(options.clone()))
            .collect(),
        serve_files: bootstrap.serve_files,
        swagger: crate::packages::serve_static::swagger_plan(
            bootstrap.swagger.as_ref(),
            &program.blob,
        ),
        context: bootstrap.context,
        fastify: bootstrap
            .fastify
            .map(|options| nest_ultrafast_runtime::fastify::Options {
                strict_media_type: options.strict_media_type,
            }),
    });
    let outcome = {
        let _realm = nest_ultrafast_runtime::realm::enter();
        boot::settle(vm.call(entry, None, Vec::new()))
    };
    boot::finish(outcome)
}

/// What `app.get()` returns for `provider`, once the container made every instance.
fn provided(container: &Container, provider: &'static lir::BootstrapProvider) -> boot::Provided {
    use nest_ultrafast_runtime::di::Make;
    let made =
        |module: u32, make: Make| boot::Provided::Instance(container.made(module as usize, &make));
    match *provider {
        lir::BootstrapProvider::Class { module, class } => {
            made(module, Make::Class(class as usize))
        }
        lir::BootstrapProvider::Value { module, value } => {
            made(module, Make::Value(value as usize))
        }
        lir::BootstrapProvider::Factory { module, factory } => {
            made(module, Make::Factory(factory as usize))
        }
        lir::BootstrapProvider::Missing { ref name } => boot::Provided::Missing(name),
    }
}

/// What runs before `bootstrap()`: the packages' start, the module-level values, the
/// `new X()` enhancers and the dynamic modules' arguments; and the `.catch()` handler.
fn prelude(
    program: &'static lir::Program,
) -> Result<(&'static Vm, Vec<Arc<Instance>>), NotStarted> {
    let vm: &'static Vm = Box::leak(Box::new(Vm::new(program)));
    // What the packages do while the application's modules load (env files), before
    // any of its code runs, as in the native `main()`.
    for (index, package) in program.packages.iter().enumerate() {
        packages::of(program, index as u32)?.start(&package.data)?;
    }
    let loading = NotStarted::Loading;
    vm.init_entities()
        .map_err(|thrown| loading(format!("the entities are invalid: {}", thrown.report())))?;
    // The application's module-level values, as its files load.
    vm.init_scope()
        .map_err(|thrown| loading(format!("module-level code threw {}", thrown.report())))?;
    // `new X()` enhancers, created when their decorator runs: before the dynamic
    // modules' arguments, as in the native `main()`.
    let mut instances = Vec::new();
    for &class in &program.instances {
        let instance = vm.construct(class, &[]).map_err(|thrown| {
            loading(format!(
                "new {}() threw {}",
                program.classes[class as usize].name,
                thrown.report()
            ))
        })?;
        instances.push(instance);
    }
    vm.init_globals().map_err(|thrown| {
        loading(format!(
            "the argument of a dynamic module threw {}",
            thrown.report()
        ))
    })?;
    // `bootstrap()` runs from here: a failed start runs its `.catch()` handler's lines.
    if let Some(function) = program.bootstrap.failure_handler {
        nest_ultrafast_runtime::on_failed_start(move || {
            if let Err(thrown) = vm.call(function, None, Vec::new()) {
                eprintln!(
                    "nest-ultrafast: the .catch() handler of bootstrap() threw {}",
                    thrown.report()
                );
            }
        });
    }
    Ok((vm, instances))
}

/// The application, with its container started (instances created, `onModuleInit` and
/// `onApplicationBootstrap` run). An error says how the process ends instead.
pub fn build(program: &'static lir::Program) -> Result<App, NotStarted> {
    let (vm, instances) = prelude(program)?;
    // `NestFactory.create()`: the logger options, then every instance. The lifecycle
    // hooks wait for `app.listen()` (below), as in the native `main()`.
    log::start(
        program.bootstrap.logger.as_ref().map(setting),
        program.bootstrap.buffer_logs,
    )
    .map_err(|thrown| thrown.report())?;
    let container = match Container::create(&graph(&program.graph), code(vm)?) {
        Ok(container) => container,
        // Nest's `ExceptionsZone`: status 1 now, or the failed start below.
        Err(error) => {
            return Err(match boot::create_failed(&error.message) {
                boot::Zone::Ended => NotStarted::Ended {
                    status: 1,
                    message: error.message,
                },
                boot::Zone::Rethrown => NotStarted::Failed(error.message),
            });
        }
    };
    let bootstrap = &program.bootstrap;
    // What `app.get()` returns, then the statements before `app.listen()`, then
    // `init()`: the hooks, and the lines `bufferLogs` kept.
    let providers = bootstrap
        .providers
        .iter()
        .map(|p| match provided(&container, p) {
            boot::Provided::Instance(injected) => Ok(injected),
            // The build resolves every `app.get()` of the statement form.
            boot::Provided::Missing(name) => Err(format!("`app.get({name})` without a provider")),
        })
        .collect::<Result<Vec<_>, String>>()?;
    vm.init_providers(providers)
        .map_err(|thrown| thrown.report())?;
    let listen_args = match bootstrap.before_listen {
        Some(function) => {
            let _realm = nest_ultrafast_runtime::realm::enter();
            vm.call(function, None, Vec::new())
                .map_err(|thrown| match thrown {
                    // A method of the application threw in Nest's `ExceptionsZone`.
                    Thrown::Exit(status) => NotStarted::Ended {
                        status,
                        message: thrown.report(),
                    },
                    thrown => NotStarted::Failed(format!("bootstrap() threw {}", thrown.report())),
                })?
        }
        None => Value::Undefined,
    };
    container.init()?;
    let mut app = App::new(port(&program.bootstrap.port));
    if let lir::Port::Value = bootstrap.port {
        app = app.port(Port::value(nth(&listen_args, 0)?));
    }
    app = routes(program, vm, &container, &instances, app)?;
    if let Some(function) = bootstrap.after_listen {
        app = app.after_listen(move |url| vm.call(function, None, vec![Value::str(url)]));
    }
    if let Some(prefix) = &bootstrap.global_prefix {
        let excluded: Vec<&str> = prefix.excluded.iter().map(String::as_str).collect();
        let written = prefix.written.as_deref().unwrap_or(&prefix.prefix);
        app = app.global_prefix_written(written, &prefix.prefix, &excluded);
    }
    if let Some(host) = &bootstrap.host {
        app = app.host(match host {
            lir::Host::Fixed { value } => Host::fixed(value),
            lir::Host::Env {
                name,
                default,
                empty_falls_back,
            } => Host::env(name, default.as_deref(), *empty_falls_back),
            lir::Host::Value => Host::value(nth(&listen_args, 1)?),
        });
    }
    if let Some(options) = &bootstrap.cors {
        app = app.cors(cors_of(options));
    }
    if let Some(failure) = bootstrap.start_failure {
        app = app.on_start_failure(failure.status);
    }
    match &bootstrap.shutdown_signals {
        Some(signals) => {
            let signals: Vec<&'static str> = signals.iter().map(String::as_str).collect();
            app = app.enable_shutdown_hooks(container, &signals);
        }
        // The instances live as long as the process, as in the native `main()`.
        None => {
            Box::leak(Box::new(container));
        }
    }
    Ok(app)
}

/// The routes, in Nest's registration order, then what package modules mount in
/// `onModuleInit`: what `app.listen()` mounts once `init()` ran.
fn routes(
    program: &'static lir::Program,
    vm: &'static Vm,
    container: &Container,
    instances: &[Arc<Instance>],
    mut app: App,
) -> Result<App, String> {
    let bootstrap = &program.bootstrap;
    let enhancers = Enhancers::new(program, vm, container, instances);
    for route in &program.routes {
        let controller =
            container.controller::<Instance>(route.module as usize, route.class as usize);
        let handler = route.handler;
        let handler = Handler {
            route: Arc::new(RouteInfo {
                class_name: &route.class_name,
                handler_name: &route.handler_name,
                class_metadata: enhancers.metadata(&route.class_metadata)?,
                handler_metadata: enhancers.metadata(&route.handler_metadata)?,
            }),
            guards: enhancers.guards(&route.guards)?,
            interceptors: enhancers.interceptors(&route.interceptors)?,
            params: enhancers.params(&route.params)?,
            arity: route.arity as usize,
            call: Box::new(move |args| vm.call(handler, Some(Arc::clone(&controller)), args)),
        };
        let mut mapped = Route::pipeline(method(route.method), &route.path, route.status, handler);
        for header in &route.headers {
            mapped = mapped.header(&header.name, &header.value);
        }
        mapped = mapped.response(match route.response {
            lir::ResponseMode::Nest => response::Mode::Nest,
            lir::ResponseMode::Passthrough => response::Mode::Passthrough,
            lir::ResponseMode::Owned => response::Mode::Owned,
            lir::ResponseMode::Sse => response::Mode::Sse,
        });
        if let Some(view) = &route.render {
            mapped = mapped.render(view);
        }
        app = app.route(mapped);
    }
    // What package modules mount in `onModuleInit`: after the routes, in hook order.
    for layers in &bootstrap.layers {
        app = app.layers(packages::of(program, layers.package)?.layers(&layers.config)?);
    }
    Ok(app)
}

fn cors_of(options: &lir::Cors) -> cors::Cors {
    let origin = options.origin.as_ref().map(|origin| match origin {
        lir::CorsOrigin::Any => cors::Origin::Any,
        lir::CorsOrigin::Fixed { value } => cors::Origin::Fixed(value.clone()),
        lir::CorsOrigin::Allowed { values } => cors::Origin::Allowed(values.clone()),
    });
    cors::Cors::new(origin)
        .methods(&options.methods)
        .allowed_headers(options.allowed_headers.as_deref())
        .exposed_headers(&options.exposed_headers)
        .credentials(options.credentials)
        .max_age(&options.max_age)
        .preflight_continue(options.preflight_continue)
        .options_success_status(options.options_success_status)
}

/// Value `index` of the array `before_listen` returned (`[port, host]`).
fn nth(values: &Value, index: usize) -> Result<Value, String> {
    Ok(nest_ultrafast_runtime::listen_arg(values, index))
}

/// The runtime's form of a [`lir::LoggerSetting`] given to `NestFactory.create()`.
fn setting(setting: &lir::LoggerSetting) -> log::Setting {
    match setting {
        lir::LoggerSetting::Levels { levels } => {
            log::Setting::Levels(levels.iter().map(|l| crate::vm::level(*l)).collect())
        }
        lir::LoggerSetting::Disabled => log::Setting::Disabled,
        // The frontend gives `NestFactory.create()` no `Logger` instance and no object
        // of the application (lower refuses one).
        lir::LoggerSetting::Logger | lir::LoggerSetting::App => log::Setting::Logger(None),
    }
}

fn port(port: &'static lir::Port) -> Port {
    match port {
        lir::Port::Fixed { value } => Port::fixed(*value),
        // Replaced by the value `before_listen` computes.
        lir::Port::Value => Port::fixed(0),
        lir::Port::Env {
            name,
            default,
            empty_falls_back: false,
        } => Port::env_or(name, *default),
        lir::Port::Env {
            name,
            default,
            empty_falls_back: true,
        } => Port::env_or_if_empty(name, *default),
    }
}

fn method(method: lir::HttpMethod) -> Method {
    match method {
        lir::HttpMethod::Get => Method::Get,
        lir::HttpMethod::Post => Method::Post,
        lir::HttpMethod::Put => Method::Put,
        lir::HttpMethod::Patch => Method::Patch,
        lir::HttpMethod::Delete => Method::Delete,
    }
}

fn extract(
    vm: &'static Vm,
    extract: &'static lir::Extract,
    data: Option<&'static str>,
) -> pipeline::Extract {
    let read: pipeline::RequestRead = match extract {
        lir::Extract::Param { name: Some(name) } => Box::new(move |req: &Request| req.param(name)),
        lir::Extract::Param { name: None } => Box::new(|req: &Request| req.params()),
        lir::Extract::Query { name: Some(name) } => {
            Box::new(move |req: &Request| req.query_value(name))
        }
        lir::Extract::Query { name: None } => Box::new(|req: &Request| req.query()),
        lir::Extract::Body { name: Some(name) } => {
            Box::new(move |req: &Request| req.body_value(name))
        }
        lir::Extract::Body { name: None } => Box::new(|req: &Request| req.body()),
        lir::Extract::Header { name } => Box::new(move |req: &Request| req.header(name)),
        lir::Extract::Headers => Box::new(|req: &Request| req.headers()),
        lir::Extract::Ip => Box::new(|req: &Request| req.ip()),
        lir::Extract::Request => Box::new(|req: &Request| req.js_object()),
        lir::Extract::File => Box::new(|req: &Request| req.uploaded_file()),
        lir::Extract::Files => Box::new(|req: &Request| req.uploaded_files()),
        lir::Extract::Response => return pipeline::Extract::Response,
        lir::Extract::Socket => return pipeline::Extract::Socket,
        lir::Extract::Payload { name } => return pipeline::Extract::Payload(name.as_deref()),
        lir::Extract::Acknowledgement => return pipeline::Extract::Acknowledgement,
        // `factory(data, ctx)`: the context is no value, the frame holds it.
        lir::Extract::Custom { function } => {
            let function = *function;
            return pipeline::Extract::Custom(Box::new(move |context| {
                vm.invoke(
                    function,
                    Call {
                        this: None,
                        object: None,
                        context: Some(Arc::clone(context)),
                        next: None,
                    },
                    vec![data.map_or(Value::Undefined, Value::str), Value::Undefined],
                )
            }));
        }
    };
    pipeline::Extract::Request(read)
}

/// Makes the guards, interceptors and pipes of the program.
struct Enhancers<'a> {
    vm: &'static Vm,
    container: &'a Container,
    /// [`lir::Program::instances`]
    instances: &'a [Arc<Instance>],
    /// [`lir::Program::schemas`]
    schemas: Vec<Arc<standard_schema::Schema>>,
    /// [`lir::Program::dtos`]
    dtos: Vec<Arc<Dto>>,
}

/// The runtime's schema of a schema tree (M21): a valibot transform calls into the VM.
fn schema_of(vm: &'static Vm, tree: &'static lir::SchemaTree) -> standard_schema::Schema {
    use nest_ultrafast_runtime::packages::{valibot, zod};
    fn zod_checks(checks: &[lir::ZodCheck]) -> Vec<zod::Check> {
        checks
            .iter()
            .map(|c| match *c {
                lir::ZodCheck::Int => zod::Check::Int,
                lir::ZodCheck::Gte { value } => zod::Check::Gte(value),
                lir::ZodCheck::Lte { value } => zod::Check::Lte(value),
                lir::ZodCheck::MinLength { value } => zod::Check::MinLength(value),
                lir::ZodCheck::MaxLength { value } => zod::Check::MaxLength(value),
            })
            .collect()
    }
    fn zod_of(schema: &lir::ZodSchema) -> zod::Schema {
        match schema {
            lir::ZodSchema::String { checks } => zod::Schema::String(zod_checks(checks)),
            lir::ZodSchema::Number { checks } => zod::Schema::Number(zod_checks(checks)),
            lir::ZodSchema::Boolean => zod::Schema::Boolean,
            lir::ZodSchema::Object { shape } => zod::Schema::Object(
                shape
                    .iter()
                    .map(|e| (js::JsString::from(e.key.as_str()), zod_of(&e.schema)))
                    .collect(),
            ),
            lir::ZodSchema::Array { element, checks } => {
                zod::Schema::Array(Box::new(zod_of(element)), zod_checks(checks))
            }
            lir::ZodSchema::Enum { values } => zod::Schema::Enum(
                values
                    .iter()
                    .map(|v| js::JsString::from(v.as_str()))
                    .collect(),
            ),
            lir::ZodSchema::Literal { value } => zod::Schema::Literal(match value {
                lir::ZodLiteral::String { value } => {
                    zod::Literal::String(js::JsString::from(value.as_str()))
                }
                lir::ZodLiteral::Number { value } => zod::Literal::Number(*value),
                lir::ZodLiteral::Bool { value } => zod::Literal::Bool(*value),
                lir::ZodLiteral::Null => zod::Literal::Null,
            }),
            lir::ZodSchema::Optional { inner } => zod::Schema::Optional(Box::new(zod_of(inner))),
            lir::ZodSchema::Nullable { inner } => zod::Schema::Nullable(Box::new(zod_of(inner))),
        }
    }
    fn valibot_of(vm: &'static Vm, schema: &'static lir::ValibotSchema) -> valibot::Schema {
        match schema {
            lir::ValibotSchema::String => valibot::Schema::String,
            lir::ValibotSchema::Number => valibot::Schema::Number,
            lir::ValibotSchema::Object { entries } => valibot::Schema::Object(
                entries
                    .iter()
                    .map(|e| {
                        (
                            js::JsString::from(e.key.as_str()),
                            valibot_of(vm, &e.schema),
                        )
                    })
                    .collect(),
            ),
            lir::ValibotSchema::Pipe { schema, actions } => valibot::Schema::Pipe(
                Box::new(valibot_of(vm, schema)),
                actions
                    .iter()
                    .map(|action| {
                        let lir::ValibotAction::Transform { function } = action;
                        let function = *function;
                        valibot::Action::Transform(js::Function::new(move |args| {
                            vm.invoke(function, Call::default(), args)
                        }))
                    })
                    .collect(),
            ),
        }
    }
    match tree {
        lir::SchemaTree::Zod { root } => standard_schema::Schema::Zod(zod_of(root)),
        lir::SchemaTree::Valibot { root } => standard_schema::Schema::Valibot(valibot_of(vm, root)),
    }
}

/// What an enhancer's method is called with.
struct Given<'a> {
    context: Option<&'a Arc<pipeline::ExecutionContext>>,
    next: Option<pipeline::CallHandler>,
    value: Value,
    metadata: Option<&'a ArgumentMetadata>,
}

/// The call of an enhancer's method: its instance, and its arguments as the lowering
/// decided them.
fn enhancer_call(
    vm: &'static Vm,
    function: lir::FuncId,
    this: &Arc<Instance>,
    args: &[lir::EnhancerArg],
    given: Given<'_>,
) -> nest_ultrafast_runtime::Outcome {
    let values = args
        .iter()
        .map(|arg| match arg {
            lir::EnhancerArg::Value => given.value.clone(),
            lir::EnhancerArg::Metadata => given.metadata.map_or(Value::Undefined, |m| m.to_js()),
            // The context and `next` are no values: the frame holds them.
            lir::EnhancerArg::Context | lir::EnhancerArg::Next | lir::EnhancerArg::Undefined => {
                Value::Undefined
            }
        })
        .collect();
    vm.invoke(
        function,
        Call {
            this: Some(Arc::clone(this)),
            object: None,
            context: given.context.map(Arc::clone),
            next: given.next,
        },
        values,
    )
}

impl<'a> Enhancers<'a> {
    fn new(
        program: &'static lir::Program,
        vm: &'static Vm,
        container: &'a Container,
        instances: &'a [Arc<Instance>],
    ) -> Self {
        let schemas = program.schemas.iter();
        Enhancers {
            vm,
            container,
            instances,
            schemas: schemas
                .map(|schema| Arc::new(schema_of(vm, &schema.tree)))
                .collect(),
            dtos: program.dtos.iter().map(dto).collect(),
        }
    }

    fn metadata(&self, entries: &'static [lir::Metadata]) -> Result<Metadata, String> {
        let mut out = Vec::new();
        for entry in entries {
            let value = self
                .vm
                .call(entry.value, None, Vec::new())
                .map_err(|thrown| format!("metadata `{}` threw {}", entry.key, thrown.report()))?;
            out.push((entry.key.as_str(), value));
        }
        Ok(Metadata::new(out))
    }

    fn params(&self, params: &'static [lir::Param]) -> Result<Vec<ParamSpec>, String> {
        params
            .iter()
            .map(|param| -> Result<ParamSpec, String> {
                Ok(ParamSpec {
                    index: param.index as usize,
                    extract: extract(self.vm, &param.extract, param.data.as_deref()),
                    metadata: ArgumentMetadata {
                        param_type: match param.param_type {
                            lir::ParamType::Body => ParamType::Body,
                            lir::ParamType::Query => ParamType::Query,
                            lir::ParamType::Param => ParamType::Param,
                            lir::ParamType::Headers => ParamType::Headers,
                            lir::ParamType::Custom => ParamType::Custom,
                            lir::ParamType::Socket => ParamType::Socket,
                            lir::ParamType::Payload => ParamType::Payload,
                            lir::ParamType::Acknowledgement => ParamType::Acknowledgement,
                        },
                        data: param.data.as_deref(),
                        metatype: match &param.metatype {
                            lir::Metatype::Undefined => Metatype::Undefined,
                            lir::Metatype::Global { name } => Metatype::Global(name),
                            lir::Metatype::Dto { index } => {
                                Metatype::Class(Arc::clone(&self.dtos[*index as usize]))
                            }
                        },
                        schema: param.schema.map(|i| Arc::clone(&self.schemas[i as usize])),
                    },
                    pipes: param
                        .pipes
                        .iter()
                        .map(|e| self.pipe(e))
                        .collect::<Result<_, _>>()?,
                })
            })
            .collect()
    }

    fn guards(&self, guards: &'static [lir::Enhancer]) -> Result<Vec<pipeline::Guard>, String> {
        guards.iter().map(|e| self.guard(e)).collect()
    }

    fn interceptors(
        &self,
        interceptors: &'static [lir::Enhancer],
    ) -> Result<Vec<pipeline::Interceptor>, String> {
        interceptors.iter().map(|e| self.interceptor(e)).collect()
    }

    fn filters(&self, filters: &'static [lir::Filter]) -> Result<Vec<gateway::Filter>, String> {
        let vm = self.vm;
        filters
            .iter()
            .map(|filter| {
                let (this, function, args) = self
                    .target(&filter.filter)
                    .ok_or("an exception filter that is no class")?;
                Ok(gateway::Filter {
                    catches: filter.catches.iter().map(String::as_str).collect(),
                    call: Box::new(move |exception, host| {
                        enhancer_call(
                            vm,
                            function,
                            &this,
                            args,
                            Given {
                                context: Some(host),
                                next: None,
                                value: exception,
                                metadata: None,
                            },
                        )
                    }),
                })
            })
            .collect()
    }

    /// A gateway with its handlers ([`lir::Gateway`]).
    fn gateway(&self, gateway: &'static lir::Gateway) -> Result<gateway::Gateway, String> {
        let vm = self.vm;
        let value = |id: lir::FuncId| -> Result<Value, String> {
            vm.call(id, None, Vec::new()).map_err(|thrown| {
                format!(
                    "the decorators of `{}` threw {}",
                    gateway.name,
                    thrown.report()
                )
            })
        };
        let this = self
            .container
            .provider::<Instance>(gateway.module as usize, gateway.class as usize);
        let method = |function: lir::FuncId| {
            let this = Arc::clone(&this);
            Box::new(move |args| vm.call(function, Some(Arc::clone(&this)), args))
        };
        let hook = |hook: &'static Option<lir::GatewayHook>| {
            let made = hook.as_ref().map(|hook| {
                Ok::<_, String>(gateway::Hook {
                    call: method(hook.function),
                    filters: self.filters(&hook.filters)?,
                })
            });
            made.transpose()
        };
        let mut handlers = Vec::new();
        for handler in &gateway.handlers {
            handlers.push(gateway::MessageHandler {
                message: value(handler.message)?,
                filters: self.filters(&handler.filters)?,
                acknowledges: handler.acknowledges,
                handler: Arc::new(Handler {
                    route: Arc::new(RouteInfo {
                        class_name: &gateway.name,
                        handler_name: &handler.handler_name,
                        class_metadata: self.metadata(&handler.class_metadata)?,
                        handler_metadata: self.metadata(&handler.handler_metadata)?,
                    }),
                    guards: self.guards(&handler.guards)?,
                    interceptors: self.interceptors(&handler.interceptors)?,
                    params: self.params(&handler.params)?,
                    arity: handler.arity as usize,
                    call: method(handler.handler),
                }),
            });
        }
        let argument = |id: Option<lir::FuncId>| id.map_or(Ok(Value::Undefined), value);
        let set_server = gateway.set_server.map(method);
        Ok(gateway::Gateway {
            name: &gateway.name,
            port: argument(gateway.port)?,
            options: argument(gateway.options)?,
            set_server: Box::new(move |server| match &set_server {
                Some(set) => set(vec![server.clone()]).map(drop),
                None => Ok(()),
            }),
            after_init: gateway.after_init.map(|function| gateway::Hook {
                call: method(function),
                filters: Vec::new(),
            }),
            handle_connection: hook(&gateway.handle_connection)?,
            handle_disconnect: hook(&gateway.handle_disconnect)?,
            handlers,
        })
    }
}

impl Enhancers<'_> {
    /// The instance, method and arguments of an enhancer of the application.
    fn target(
        &self,
        enhancer: &'static lir::Enhancer,
    ) -> Option<(Arc<Instance>, lir::FuncId, &'static [lir::EnhancerArg])> {
        match enhancer {
            lir::Enhancer::Class {
                module,
                class,
                role,
                method,
                args,
            } => Some((
                self.container.instance::<Instance>(
                    *module as usize,
                    *class as usize,
                    role_of(*role),
                ),
                *method,
                args,
            )),
            lir::Enhancer::Instance {
                instance,
                method,
                args,
            } => Some((
                Arc::clone(&self.instances[*instance as usize]),
                *method,
                args,
            )),
            _ => None,
        }
    }

    /// A package's enhancer, through its package.
    fn package(
        &self,
        enhancer: &'static lir::Enhancer,
        kind: Kind,
    ) -> Result<packages::Enhancer, String> {
        let lir::Enhancer::Package {
            package,
            name,
            module,
            class,
            role,
        } = enhancer
        else {
            return Err("not a package's enhancer".to_owned());
        };
        packages::of(self.vm.program, *package)?.enhancer(
            name,
            kind,
            InstanceOf {
                container: self.container,
                module: *module as usize,
                class: *class as usize,
                role: role_of(*role),
            },
        )
    }

    fn guard(&self, enhancer: &'static lir::Enhancer) -> Result<pipeline::Guard, String> {
        let vm = self.vm;
        if let Some((this, function, args)) = self.target(enhancer) {
            return Ok(pipeline::guard(move |context| {
                enhancer_call(
                    vm,
                    function,
                    &this,
                    args,
                    Given {
                        context: Some(context),
                        next: None,
                        value: Value::Undefined,
                        metadata: None,
                    },
                )
            }));
        }
        match self.package(enhancer, Kind::Guard)? {
            packages::Enhancer::Guard(guard) => Ok(guard),
            _ => Err("a package's guard that is no guard".to_owned()),
        }
    }

    fn interceptor(
        &self,
        enhancer: &'static lir::Enhancer,
    ) -> Result<pipeline::Interceptor, String> {
        let vm = self.vm;
        if let lir::Enhancer::ClassSerializer = enhancer {
            return Ok(serializer::class_serializer_interceptor());
        }
        if let lir::Enhancer::StandardSchemaSerializer {
            default,
            handler,
            class,
        } = enhancer
        {
            let schema = |index: &Option<u32>| index.map(|i| Arc::clone(&self.schemas[i as usize]));
            return Ok(standard_schema::serializer_interceptor(
                standard_schema::SerializerOptions {
                    default: schema(default),
                    handler: schema(handler),
                    class: schema(class),
                },
            ));
        }
        if let Some((this, function, args)) = self.target(enhancer) {
            return Ok(pipeline::interceptor(move |context, next| {
                enhancer_call(
                    vm,
                    function,
                    &this,
                    args,
                    Given {
                        context: Some(context),
                        next: Some(next),
                        value: Value::Undefined,
                        metadata: None,
                    },
                )
            }));
        }
        match self.package(enhancer, Kind::Interceptor)? {
            packages::Enhancer::Interceptor(interceptor) => Ok(interceptor),
            _ => Err("a package's interceptor that is no interceptor".to_owned()),
        }
    }

    fn pipe(&self, enhancer: &'static lir::Enhancer) -> Result<pipeline::Pipe, String> {
        let vm = self.vm;
        match enhancer {
            lir::Enhancer::ParsePipe { pipe, options } => {
                let given = pipes::Options::new(options.status, &options.error, options.optional);
                let version = options.version.as_deref();
                return Ok(match pipe {
                    lir::ParsePipe::Int => {
                        pipeline::parse_pipe(move |v| pipes::parse_int(v, given))
                    }
                    lir::ParsePipe::Float => {
                        pipeline::parse_pipe(move |v| pipes::parse_float(v, given))
                    }
                    lir::ParsePipe::Bool => {
                        pipeline::parse_pipe(move |v| pipes::parse_bool(v, given))
                    }
                    lir::ParsePipe::Uuid => {
                        pipeline::parse_pipe(move |v| pipes::parse_uuid(v, version, given))
                    }
                });
            }
            lir::Enhancer::ParseFilePipe { options } => {
                use nest_ultrafast_runtime::packages::multer::parse_file;
                return Ok(parse_file::pipe(parse_file::ParseFile {
                    status: options.status,
                    error: &options.error,
                    file_is_required: options.file_is_required,
                    validators: options
                        .validators
                        .iter()
                        .map(|v| match v {
                            lir::FileValidator::MaxSize {
                                max_size,
                                message,
                                error_message,
                            } => parse_file::FileValidator::MaxSize {
                                max_size: *max_size,
                                message: message.as_deref(),
                                error_message: error_message.as_deref(),
                            },
                            lir::FileValidator::FileType {
                                file_type,
                                regexp,
                                error_message,
                                skip_magic_numbers_validation,
                                fallback_to_mimetype,
                                override_mime_type,
                            } => parse_file::FileValidator::FileType {
                                file_type,
                                regexp: *regexp,
                                error_message: error_message.as_deref(),
                                skip_magic_numbers_validation: *skip_magic_numbers_validation,
                                fallback_to_mimetype: *fallback_to_mimetype,
                                override_mime_type: *override_mime_type,
                            },
                        })
                        .collect(),
                    from_12_7_0: options.from_12_7_0,
                }));
            }
            lir::Enhancer::StandardSchemaPipe { options } => {
                return Ok(standard_schema::validation_pipe(
                    standard_schema::PipeOptions {
                        transform: options.transform,
                        validate_custom_decorators: options.validate_custom_decorators,
                        status: options.status,
                        error: &options.error,
                        max_error_messages_length: options
                            .max_error_messages_length
                            .unwrap_or(f64::INFINITY),
                    },
                ));
            }
            lir::Enhancer::ValidationPipe {
                options,
                exception_factory,
            } => {
                let options = validation::Options {
                    transform: options.transform,
                    disable_error_messages: options.disable_error_messages,
                    whitelist: options.whitelist,
                    forbid_non_whitelisted: options.forbid_non_whitelisted,
                    forbid_unknown_values: options.forbid_unknown_values,
                    skip_missing_properties: options.skip_missing_properties,
                    stop_at_first_error: options.stop_at_first_error,
                    validate_custom_decorators: options.validate_custom_decorators,
                };
                return Ok(match *exception_factory {
                    None => validation::validation_pipe(options),
                    Some(function) => validation::validation_pipe_with(
                        options,
                        Arc::new(move |errors| vm.invoke(function, Call::default(), vec![errors])),
                    ),
                });
            }
            _ => {}
        }
        if let Some((this, function, args)) = self.target(enhancer) {
            return Ok(pipeline::pipe(move |value, metadata| {
                enhancer_call(
                    vm,
                    function,
                    &this,
                    args,
                    Given {
                        context: None,
                        next: None,
                        value,
                        metadata: Some(metadata),
                    },
                )
            }));
        }
        match self.package(enhancer, Kind::Pipe)? {
            packages::Enhancer::Pipe(pipe) => Ok(pipe),
            _ => Err("a package's pipe that is no pipe".to_owned()),
        }
    }
}

fn role_of(role: lir::Role) -> di::Role {
    match role {
        lir::Role::Injectable => di::Role::Injectable,
        lir::Role::Enhancer => di::Role::Enhancer,
    }
}

fn dto(dto: &'static lir::Dto) -> Arc<Dto> {
    Arc::new(Dto {
        name: &dto.name,
        printed: dto.printed.as_deref(),
        define_fields: dto.define_fields,
        properties: dto
            .properties
            .iter()
            .map(|p| {
                let rules = p
                    .rules
                    .iter()
                    .map(|rule| match rule {
                        lir::Rule::IsString => Rule::IsString,
                        lir::Rule::IsInt => Rule::IsInt,
                        lir::Rule::IsNumber => Rule::IsNumber,
                        lir::Rule::IsBoolean => Rule::IsBoolean,
                        lir::Rule::IsNotEmpty => Rule::IsNotEmpty,
                        lir::Rule::IsOptional => Rule::IsOptional,
                        lir::Rule::Min { value } => Rule::Min(*value),
                        lir::Rule::Max { value } => Rule::Max(*value),
                        lir::Rule::Length { min, max } => Rule::Length(*min, *max),
                    })
                    .collect();
                (p.name.as_str(), rules)
            })
            .collect(),
    })
}

/// An instance the container made from a factory below.
fn instance(instance: &di::Instance) -> Arc<Instance> {
    Arc::clone(instance)
        .downcast::<Instance>()
        .expect("the engine creates every class of the application")
}

/// The container's code: one factory per class of the application (its hooks and, for
/// a provider, its methods by name), one per class of a package (from the package),
/// and the `useValue`/`useFactory` functions.
fn code(vm: &'static Vm) -> Result<Code, String> {
    let program = vm.program;
    let mut classes = Vec::new();
    for (index, class) in program.classes.iter().enumerate() {
        let index = index as u32;
        let mut factory = Factory::new(move |deps| {
            vm.construct(index, deps)
                .map(|instance| instance as di::Instance)
        });
        for hook in &class.hooks {
            let f = hook.function;
            factory = match hook.hook {
                lir::Hook::OnModuleInit => {
                    factory.on_module_init(move |i| vm.call(f, Some(instance(i)), Vec::new()))
                }
                lir::Hook::OnApplicationBootstrap => factory
                    .on_application_bootstrap(move |i| vm.call(f, Some(instance(i)), Vec::new())),
                lir::Hook::OnModuleDestroy => {
                    factory.on_module_destroy(move |i| vm.call(f, Some(instance(i)), Vec::new()))
                }
                lir::Hook::BeforeApplicationShutdown => {
                    factory.before_application_shutdown(move |i, signal| {
                        vm.call(f, Some(instance(i)), vec![signal])
                    })
                }
                lir::Hook::OnApplicationShutdown => {
                    factory.on_application_shutdown(move |i, signal| {
                        vm.call(f, Some(instance(i)), vec![signal])
                    })
                }
            };
        }
        if let Some(methods) = &class.dispatch {
            factory = factory.dispatch(move |i, name, args| {
                let method = methods.iter().find(|m| m.name == name)?;
                Some(vm.call(method.function, Some(instance(i)), args))
            });
        }
        classes.push(factory);
    }
    for class in &program.package_classes {
        let package = &program.packages[class.package as usize];
        classes.push(match &class.factory {
            None => Factory::new(di::token_only),
            Some(factory) => packages::of(program, class.package)?.factory(
                &class.name,
                factory,
                &package.data,
            )?,
        });
    }
    let values: Vec<di::ValueFn> = program
        .values
        .iter()
        .map(|&f| -> di::ValueFn { Box::new(move || vm.call(f, None, Vec::new())) })
        .collect();
    let factories: Vec<di::FactoryFn> = program
        .factories
        .iter()
        .map(|&f| -> di::FactoryFn { Box::new(move |args| vm.call(f, None, args)) })
        .collect();
    Ok(Code {
        classes,
        values,
        factories,
    })
}

fn token(token: &lir::Token) -> di::Token {
    match token {
        lir::Token::Class { index } => di::Token::Class(*index as usize),
        lir::Token::Name { value } => di::Token::Name(value.clone()),
        lir::Token::Symbol { index } => di::Token::Symbol(*index as usize),
        lir::Token::Undefined => di::Token::Undefined,
        lir::Token::Global { name } => di::Token::Global(name.clone()),
        lir::Token::Builtin { name } => di::Token::Builtin(name.clone()),
    }
}

fn dep(dep: &lir::Dep) -> Dep {
    Dep {
        token: token(&dep.token),
        optional: dep.optional,
        key: dep.key.clone(),
    }
}

fn entry<T, U>(entry: &Option<T>, f: impl Fn(&T) -> U) -> Entry<U> {
    match entry {
        Some(item) => Entry::Defined(f(item)),
        None => Entry::Undefined,
    }
}

/// The container's graph, from its LIR form.
pub fn graph(graph: &lir::Graph) -> Graph {
    Graph {
        classes: graph
            .classes
            .iter()
            .map(|c| ClassDef::new(&c.name, c.deps.iter().map(dep).collect()))
            .collect(),
        modules: graph
            .modules
            .iter()
            .map(|m| {
                ModuleDef::new(&m.name)
                    .metatype(&m.metatype)
                    .global(m.global)
                    .imports(
                        m.imports
                            .iter()
                            .map(|e| entry(e, |&i| i as usize))
                            .collect(),
                    )
                    .dynamic_imports(m.dynamic_imports as usize)
                    .providers(
                        m.providers
                            .iter()
                            .map(|e| {
                                entry(e, |def| {
                                    di::ProviderDef::new(
                                        token(&def.token),
                                        match &def.provide {
                                            lir::Provide::Class { class } => {
                                                di::Provide::Class(*class as usize)
                                            }
                                            lir::Provide::Value { value } => {
                                                di::Provide::Value(*value as usize)
                                            }
                                            lir::Provide::Factory { factory, inject } => {
                                                di::Provide::Factory {
                                                    factory: *factory as usize,
                                                    inject: inject.iter().map(dep).collect(),
                                                }
                                            }
                                            lir::Provide::Existing { token: t } => {
                                                di::Provide::Existing(token(t))
                                            }
                                        },
                                    )
                                })
                            })
                            .collect(),
                    )
                    .controllers(
                        m.controllers
                            .iter()
                            .map(|e| entry(e, |&i| i as usize))
                            .collect(),
                    )
                    .exports(
                        m.exports
                            .iter()
                            .map(|e| {
                                entry(e, |export| match export {
                                    lir::Export::Token { token: t } => Export::Token(token(t)),
                                    lir::Export::Module { module } => {
                                        Export::Module(*module as usize)
                                    }
                                })
                            })
                            .collect(),
                    )
                    .injectables(m.injectables.iter().map(|&i| i as usize).collect())
                    .enhancers(m.enhancers.iter().map(|&i| i as usize).collect())
            })
            .collect(),
        symbols: graph.symbols.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each switch of the LIR's `releases` reaches the runtime's field of the same name:
    /// one switch `false` at a time gives a runtime record with only that field `false`.
    /// (`run()` hands the record to `releases::set`; it is process-wide, so the test
    /// converts without setting it.)
    #[test]
    fn each_release_switch_reaches_the_runtime() {
        let latest = serde_json::to_value(lir::Releases::LATEST).unwrap();
        let names: Vec<&String> = latest.as_object().unwrap().keys().collect();
        assert_eq!(names.len(), 24, "{names:?}");
        assert_eq!(
            releases(&lir::Releases::LATEST),
            nest_ultrafast_runtime::releases::Releases::LATEST
        );
        let mut seen = Vec::new();
        for name in names {
            let mut value = latest.clone();
            value[name.as_str()] = serde_json::Value::Bool(false);
            let one: lir::Releases = serde_json::from_value(value).unwrap();
            let printed = format!("{:?}", releases(&one));
            assert_eq!(printed.matches("false").count(), 1, "{name}: {printed}");
            // `prefixNotFound` -> `prefix_not_found`, `express53` -> `express_53`.
            let at = printed.find(": false").unwrap();
            let field = printed[..at].rsplit(' ').next().unwrap().to_owned();
            assert_eq!(
                field.replace('_', "").to_lowercase(),
                name.to_lowercase(),
                "{printed}"
            );
            seen.push(field);
        }
        seen.sort();
        seen.dedup();
        assert_eq!(seen.len(), 24);
    }

    fn source() -> lir::Source {
        lir::Source {
            file: "src/app.ts".into(),
            line: 1,
            column: 1,
        }
    }

    fn class(name: &str) -> lir::Class {
        lir::Class {
            name: name.into(),
            source: source(),
            fields: vec![],
            hooks: vec![],
            dispatch: None,
            constructor: None,
        }
    }

    /// The engine's container refuses a wiring Nest refuses, with Nest's words: the
    /// build checks it first (`difftest/wiring.mjs --engine`), and a program that got
    /// past that would still not start differently from Nest.
    #[test]
    fn a_wiring_error_stops_the_engine_with_nests_message() {
        let program = lir::Program {
            lir_version: lir::LIR_VERSION,
            blob: Vec::new(),
            bootstrap: lir::Bootstrap {
                port: lir::Port::Fixed { value: 3000 },
                global_prefix: None,
                shutdown_signals: None,
                after_listen: None,
                layers: vec![],
                host: None,
                cors: None,
                start_failure: None,
                before_listen: None,
                providers: vec![],
                logger: None,
                buffer_logs: false,
                failure_handler: None,
                entry: None,
                sites: Vec::new(),
                raw_body: false,
                force_close_connections: false,
                no_body_parser: false,
                no_abort_on_error: false,
                static_assets: Vec::new(),
                serve_files: false,
                swagger: None,
                route_lines: Vec::new(),
                releases: lir::Releases::LATEST,
                context: false,
                fastify: None,
            },
            graph: lir::Graph {
                classes: vec![
                    lir::ClassDef {
                        name: "AppController".into(),
                        deps: vec![lir::Dep {
                            token: lir::Token::Class { index: 1 },
                            optional: false,
                            key: None,
                        }],
                    },
                    lir::ClassDef {
                        name: "CatsService".into(),
                        deps: vec![],
                    },
                ],
                modules: vec![lir::ModuleDef {
                    name: "AppModule".into(),
                    metatype: "AppModule".into(),
                    global: false,
                    imports: vec![],
                    dynamic_imports: 0,
                    providers: vec![],
                    controllers: vec![Some(0)],
                    exports: vec![],
                    injectables: vec![],
                    enhancers: vec![],
                }],
                symbols: vec![],
            },
            classes: vec![class("AppController"), class("CatsService")],
            functions: vec![],
            globals: vec![],
            scope: vec![],
            values: vec![],
            factories: vec![],
            dtos: vec![],
            entities: vec![],
            instances: vec![],
            packages: vec![],
            schemas: vec![],
            package_classes: vec![],
            gateways: Vec::new(),
            gateway_releases: None,
            routes: vec![],
        };
        lir::verify(&program).unwrap();
        // Nest's `ExceptionsZone` around `NestFactory.create()`: status 1, and the
        // process's own line says why.
        let Err(NotStarted::Ended { status: 1, message }) = build(Box::leak(Box::new(program)))
        else {
            panic!("the container started, or the start did not end with status 1");
        };
        assert!(
            message.starts_with(
                "Nest can't resolve dependencies of the AppController (?). Please make sure that the argument CatsService at index [0] is available in the AppModule module."
            ),
            "{message}"
        );
    }
}
