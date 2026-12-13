//! Builds the runtime's application from a [`lir::Program`]: the container's graph and
//! code, the controllers, the routes and the bootstrap settings, with every piece of
//! application code a call into the [`Vm`].
//!
//! It is the engine's counterpart of the native backend's `main()`: the same runtime
//! types, assembled at startup from data instead of at build time from Rust source.

use std::{process::ExitCode, sync::Arc};

use nest_ultrafast_lir as lir;
use nest_ultrafast_runtime::{
    App, Method, Port, Request, Route, Value,
    di::{self, ClassDef, Code, Container, Dep, Entry, Export, Factory, Graph, ModuleDef},
    pipeline::{
        self, ArgumentMetadata, Handler, Metadata, Metatype, ParamSpec, ParamType, RouteInfo,
    },
    pipes,
    validation::{Dto, Rule},
};

use crate::vm::{Instance, Vm};

/// Starts the application and serves until the process is stopped, like the
/// `bootstrap()` of the native backend's `main()`.
pub fn run(program: &'static lir::Program) -> ExitCode {
    match build(program) {
        Ok(app) => app.run(),
        Err(message) => {
            eprintln!("nest-ultrafast: {message}");
            ExitCode::FAILURE
        }
    }
}

/// The application, with its container started (instances created, `onModuleInit` and
/// `onApplicationBootstrap` run). An error is what the process prints before exiting.
pub fn build(program: &'static lir::Program) -> Result<App, String> {
    let vm: &'static Vm = Box::leak(Box::new(Vm::new(program)));
    vm.init_globals().map_err(|thrown| {
        format!(
            "the argument of a dynamic module threw {}",
            thrown.describe()
        )
    })?;
    let container = Container::start(&graph(&program.graph), code(vm))?;
    let dtos: Vec<Arc<Dto>> = program.dtos.iter().map(dto).collect();
    let pipes = |list: &[lir::Enhancer]| -> Vec<pipeline::Pipe> { list.iter().map(pipe).collect() };

    let mut app = App::new(port(&program.bootstrap.port));
    for route in &program.routes {
        let controller =
            container.controller::<Instance>(route.module as usize, route.class as usize);
        let metadata = |entries: &'static [lir::Metadata]| -> Result<Metadata, String> {
            let mut out = Vec::new();
            for entry in entries {
                let value = vm.call(entry.value, None, Vec::new()).map_err(|thrown| {
                    format!("metadata `{}` threw {}", entry.key, thrown.describe())
                })?;
                out.push((entry.key.as_str(), value));
            }
            Ok(Metadata::new(out))
        };
        let params = route
            .params
            .iter()
            .map(|param| ParamSpec {
                index: param.index as usize,
                extract: extract(&param.extract),
                metadata: ArgumentMetadata {
                    param_type: match param.param_type {
                        lir::ParamType::Body => ParamType::Body,
                        lir::ParamType::Query => ParamType::Query,
                        lir::ParamType::Param => ParamType::Param,
                        lir::ParamType::Headers => ParamType::Headers,
                    },
                    data: param.data.as_deref(),
                    metatype: match &param.metatype {
                        lir::Metatype::Undefined => Metatype::Undefined,
                        lir::Metatype::Global { name } => Metatype::Global(name),
                        lir::Metatype::Dto { index } => {
                            Metatype::Class(Arc::clone(&dtos[*index as usize]))
                        }
                    },
                },
                pipes: pipes(&param.pipes),
            })
            .collect();
        let handler = route.handler;
        let handler = Handler {
            route: Arc::new(RouteInfo {
                class_name: &route.class_name,
                handler_name: &route.handler_name,
                class_metadata: metadata(&route.class_metadata)?,
                handler_metadata: metadata(&route.handler_metadata)?,
            }),
            guards: Vec::new(),
            interceptors: Vec::new(),
            params,
            arity: route.arity as usize,
            call: Box::new(move |args| vm.call(handler, Some(Arc::clone(&controller)), args)),
        };
        let mut mapped = Route::pipeline(method(route.method), &route.path, route.status, handler);
        for header in &route.headers {
            mapped = mapped.header(&header.name, &header.value);
        }
        app = app.route(mapped);
    }
    let bootstrap = &program.bootstrap;
    if let Some(function) = bootstrap.after_listen {
        app = app.after_listen(move |url| vm.call(function, None, vec![Value::str(url)]));
    }
    if let Some(prefix) = &bootstrap.global_prefix {
        let excluded: Vec<&str> = prefix.excluded.iter().map(String::as_str).collect();
        app = app.global_prefix(&prefix.prefix, &excluded);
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

fn port(port: &'static lir::Port) -> Port {
    match port {
        lir::Port::Fixed { value } => Port::fixed(*value),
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

fn extract(extract: &'static lir::Extract) -> pipeline::Extract {
    match extract {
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
    }
}

fn pipe(enhancer: &lir::Enhancer) -> pipeline::Pipe {
    match enhancer {
        lir::Enhancer::ParsePipe { pipe } => pipeline::parse_pipe(match pipe {
            lir::ParsePipe::Int => pipes::parse_int,
            lir::ParsePipe::Float => pipes::parse_float,
            lir::ParsePipe::Bool => pipes::parse_bool,
        }),
    }
}

fn dto(dto: &'static lir::Dto) -> Arc<Dto> {
    Arc::new(Dto {
        name: &dto.name,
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
/// a provider, its methods by name), and the `useValue`/`useFactory` functions.
fn code(vm: &'static Vm) -> Code {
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
    Code {
        classes,
        values,
        factories,
    }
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
