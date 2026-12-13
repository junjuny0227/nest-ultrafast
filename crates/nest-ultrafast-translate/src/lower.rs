//! Lowering: the IR, with Nest's semantics applied, as a [`lir::Program`].
//!
//! This is the one place that decides what a Nest application does: which routes in
//! which order, which class is a controller of which module, which methods are
//! lifecycle hooks, how a parameter is read, what each statement of a body computes
//! and in which order. Backends only carry the result out: the engine interprets the
//! program, and the native backend is to print Rust from it.
//!
//! LIR 1 covers what the engine runs today. Everything else is reported as a located
//! `NU0011` diagnostic ([`ENGINE_CODE`]) instead of being left out: an engine build
//! never behaves differently from what the source says, and never quietly falls back
//! to the native backend.

use std::collections::HashMap;

use nest_ultrafast_lir as lir;
use nest_ultrafast_runtime::di::{self, Entry};

use crate::{
    codegen::{meta_key, shutdown_signals},
    ir::{
        ArrayMethod, AssignOp, BinaryOp, DepKind, Enhancer, EnhancerKind, Expr, Fallback, Global,
        HttpMethod, LogicalOp, MetadataEntry, Metatype, ParamDecorator, ParamKind, Pipe, PortExpr,
        Program, Property, Receiver, Source, Stmt, Target, UnaryOp, UpdateOp,
    },
    nest::{builtin_exception, mapped_routes, normalize_prefix},
    wiring::{Class, Diagnostic, Shape, Wiring},
};

/// The diagnostic code of what the engine cannot run yet (docs/diagnostics.md).
pub const ENGINE_CODE: &str = "NU0011";

const ENGINE_HELP: &str = "the engine (`nest-ultrafast build --engine`) does not run this yet; build without `--engine` to use the native backend, which does";

/// The lifecycle hooks, in the order Nest calls them, and whether they run only with
/// `enableShutdownHooks()`.
const HOOKS: [(&str, lir::Hook, bool); 5] = [
    ("onModuleInit", lir::Hook::OnModuleInit, false),
    (
        "onApplicationBootstrap",
        lir::Hook::OnApplicationBootstrap,
        false,
    ),
    ("onModuleDestroy", lir::Hook::OnModuleDestroy, true),
    (
        "beforeApplicationShutdown",
        lir::Hook::BeforeApplicationShutdown,
        true,
    ),
    (
        "onApplicationShutdown",
        lir::Hook::OnApplicationShutdown,
        true,
    ),
];

/// Lowers a program that [`crate::check`] accepted. `Ok(Err(diagnostics))` lists what
/// the engine cannot run; `Err` is a translator bug.
pub fn lower(program: &Program) -> Result<Result<lir::Program, Vec<Diagnostic>>, String> {
    let mut diagnostics = unsupported_application_parts(program);
    if !diagnostics.is_empty() {
        return Ok(Err(diagnostics));
    }
    let wiring = Wiring::new(program)?;
    let plan = wiring
        .plan()
        .map_err(|found| format!("the wiring is invalid: {}", found[0].message))?;
    let shapes = wiring
        .shapes(&plan)
        .map_err(|found| format!("the providers cannot be translated: {}", found[0].message))?;

    let mut lowering = Lowering {
        program,
        wiring: &wiring,
        shapes: &shapes,
        methods: HashMap::new(),
        functions: Vec::new(),
        globals: HashMap::new(),
        diagnostics: Vec::new(),
    };
    lowering.declare_methods();
    let classes = lowering.classes()?;
    let mut globals = Vec::new();
    for (m, module) in program.modules.iter().enumerate() {
        for arg in &module.args {
            let id = lowering.value_function(
                format!("{}.{}", module.name, arg.name),
                &module.source,
                &arg.value,
                None,
            )?;
            lowering
                .globals
                .insert((m, arg.name.clone()), globals.len() as u32);
            globals.push(id);
        }
    }
    let values = lowering.values()?;
    let factories = lowering.factories()?;
    let routes = lowering.routes(&plan.modules)?;
    let bootstrap = lowering.bootstrap()?;
    diagnostics.append(&mut lowering.diagnostics);
    if !diagnostics.is_empty() {
        diagnostics.dedup();
        return Ok(Err(diagnostics));
    }
    let functions = lowering
        .functions
        .into_iter()
        .map(|f| f.ok_or("a declared method was never lowered"))
        .collect::<Result<Vec<_>, _>>()?;
    let lowered = lir::Program {
        lir_version: lir::LIR_VERSION,
        bootstrap,
        graph: graph(&wiring.graph),
        classes,
        functions,
        globals,
        values,
        factories,
        dtos: program
            .dtos
            .iter()
            .map(|dto| lir::Dto {
                name: dto.name.clone(),
                properties: dto
                    .properties
                    .iter()
                    .map(|p| lir::DtoProperty {
                        name: p.name.clone(),
                        rules: p.rules.iter().map(rule).collect(),
                    })
                    .collect(),
            })
            .collect(),
        routes,
    };
    lir::verify(&lowered).map_err(|error| format!("the lowered program is invalid: {error}"))?;
    Ok(Ok(lowered))
}

fn diagnostic(source: &Source, message: String) -> Diagnostic {
    Diagnostic {
        code: ENGINE_CODE,
        message,
        help: Some(ENGINE_HELP.to_owned()),
        file: source.file.clone(),
        line: source.line,
        column: source.column,
    }
}

/// What LIR 1 has no instructions for: entities, packages, and every guard,
/// interceptor and pipe but Nest's parse pipes.
fn unsupported_application_parts(program: &Program) -> Vec<Diagnostic> {
    let mut found = Vec::new();
    for entity in &program.entities {
        found.push(diagnostic(
            &entity.source,
            format!(
                "`new {}()` (a class created with `new`) is not supported in engine mode yet",
                entity.name
            ),
        ));
    }
    for module in &program.modules {
        if let Some(call) = &module.package {
            found.push(diagnostic(
                &module.source,
                format!(
                    "`{}.{}()` of {} is not supported in engine mode yet",
                    call.export, call.method, call.specifier
                ),
            ));
        }
        for app in &module.enhancers {
            found.push(diagnostic(
                &app.source,
                format!(
                    "`APP_{}` providers are not supported in engine mode yet",
                    kind_name(app.kind).to_uppercase()
                ),
            ));
        }
    }
    for global in &program.bootstrap.globals {
        if !(global.kind == EnhancerKind::Pipe
            && matches!(global.enhancer, Enhancer::ParsePipe { .. }))
        {
            found.push(diagnostic(&global.source, enhancer_message(global.kind)));
        }
    }
    let classes = program
        .providers
        .iter()
        .map(|p| (&p.name, &p.deps, &p.methods))
        .chain(
            program
                .controllers
                .iter()
                .map(|c| (&c.name, &c.deps, &c.methods)),
        );
    for (name, deps, methods) in classes {
        for dep in deps {
            if let crate::ir::Token::Package {
                specifier,
                name: class,
            } = &dep.token
            {
                found.push(diagnostic(
                    &dep.source,
                    format!("`{class}` of {specifier} is not supported in engine mode yet"),
                ));
            }
        }
        for method in methods {
            if let Some(decorator) = method.decorators.first() {
                found.push(diagnostic(
                    &decorator.source,
                    format!(
                        "`@{}()` of {} is not supported in engine mode yet",
                        decorator.name, decorator.specifier
                    ),
                ));
            }
            if method.param_kinds.iter().any(|k| *k != ParamKind::Value) {
                found.push(diagnostic(&method.source, format!("`{name}.{}()` takes an `ExecutionContext` or a `CallHandler`, which the engine does not support yet", method.name)));
            }
        }
    }
    for controller in &program.controllers {
        let mut enhancers = |kind: EnhancerKind, list: &[Enhancer], source: &Source| {
            for enhancer in list {
                if !(kind == EnhancerKind::Pipe && matches!(enhancer, Enhancer::ParsePipe { .. })) {
                    found.push(diagnostic(source, enhancer_message(kind)));
                }
            }
        };
        enhancers(EnhancerKind::Guard, &controller.guards, &controller.source);
        enhancers(
            EnhancerKind::Interceptor,
            &controller.interceptors,
            &controller.source,
        );
        enhancers(EnhancerKind::Pipe, &controller.pipes, &controller.source);
        for route in &controller.routes {
            enhancers(EnhancerKind::Guard, &route.guards, &route.source);
            enhancers(
                EnhancerKind::Interceptor,
                &route.interceptors,
                &route.source,
            );
            enhancers(EnhancerKind::Pipe, &route.pipes, &route.source);
            for param in &route.params {
                enhancers(EnhancerKind::Pipe, &param.pipes, &route.source);
            }
        }
    }
    found.dedup();
    found
}

fn enhancer_message(kind: EnhancerKind) -> String {
    match kind {
        EnhancerKind::Guard => "guards are not supported in engine mode yet".to_owned(),
        EnhancerKind::Interceptor => "interceptors are not supported in engine mode yet".to_owned(),
        EnhancerKind::Pipe => "pipes other than `ParseIntPipe`, `ParseFloatPipe` and `ParseBoolPipe` are not supported in engine mode yet".to_owned(),
    }
}

fn kind_name(kind: EnhancerKind) -> &'static str {
    match kind {
        EnhancerKind::Guard => "guard",
        EnhancerKind::Interceptor => "interceptor",
        EnhancerKind::Pipe => "pipe",
    }
}

/// A method's function and what calls need to know about it.
#[derive(Clone)]
struct MethodInfo {
    function: lir::FuncId,
}

struct Lowering<'a> {
    program: &'a Program,
    wiring: &'a Wiring<'a>,
    shapes: &'a [Vec<Shape>],
    /// `(class id, method name)`: route handlers and methods.
    methods: HashMap<(String, String), MethodInfo>,
    /// Methods are declared first (`None`) so that bodies can call each other.
    functions: Vec<Option<lir::Function>>,
    /// `(module, argument name)` of a dynamic module's argument.
    globals: HashMap<(usize, String), u32>,
    diagnostics: Vec<Diagnostic>,
}

impl<'a> Lowering<'a> {
    fn declare_methods(&mut self) {
        let wiring = self.wiring;
        for class in &wiring.classes {
            let names: Vec<&str> = match class {
                Class::Controller(c) => c
                    .routes
                    .iter()
                    .map(|r| r.handler.as_str())
                    .chain(c.methods.iter().map(|m| m.name.as_str()))
                    .collect(),
                Class::Provider(p) => p.methods.iter().map(|m| m.name.as_str()).collect(),
            };
            for name in names {
                let key = (class.id().to_owned(), name.to_owned());
                if self.methods.contains_key(&key) {
                    continue;
                }
                self.methods.insert(
                    key,
                    MethodInfo {
                        function: self.functions.len() as u32,
                    },
                );
                self.functions.push(None);
            }
        }
    }

    fn method(&self, class: &str, name: &str) -> lir::FuncId {
        self.methods[&(class.to_owned(), name.to_owned())].function
    }

    fn add(&mut self, function: lir::Function) -> lir::FuncId {
        self.functions.push(Some(function));
        (self.functions.len() - 1) as u32
    }

    /// The classes, with their methods' bodies lowered.
    fn classes(&mut self) -> Result<Vec<lir::Class>, String> {
        let (wiring, all_shapes, program) = (self.wiring, self.shapes, self.program);
        let mut out = Vec::new();
        for (index, class) in wiring.classes.iter().enumerate() {
            let mut fields = Vec::new();
            for (d, (dep, shape)) in class.deps().iter().zip(&all_shapes[index]).enumerate() {
                if *shape == Shape::Value && dep.kind != DepKind::Parameter {
                    fields.push(lir::Field {
                        name: dep.name.clone(),
                        init: lir::FieldInit::Dep { index: d as u32 },
                    });
                }
            }
            for f in class.fields() {
                let init = match &f.value {
                    None => lir::FieldInit::Undefined,
                    Some(value) => lir::FieldInit::Value {
                        function: self.value_function(
                            format!("{}.{}", class.name(), f.name),
                            &f.source,
                            value,
                            None,
                        )?,
                    },
                };
                fields.push(lir::Field {
                    name: f.name.clone(),
                    init,
                });
            }
            let this = ThisClass {
                index: index as u32,
                class: *class,
                fields: fields.iter().map(|f| f.name.clone()).collect(),
            };
            if let Class::Controller(controller) = class {
                for route in &controller.routes {
                    let id = self.method(class.id(), &route.handler);
                    let params: Vec<&str> = route.params.iter().map(|p| p.name.as_str()).collect();
                    let function = self.function(
                        Spec {
                            name: format!("{}.{}", class.name(), route.handler),
                            source: &route.source,
                            params: &params,
                            is_async: route.is_async,
                            this: Some(&this),
                            module: None,
                            url: false,
                        },
                        Body::Statements(&route.body),
                    )?;
                    self.functions[id as usize] = Some(function);
                }
            }
            for method in class.methods() {
                let id = self.method(class.id(), &method.name);
                if self.functions[id as usize].is_some() {
                    continue;
                }
                let params: Vec<&str> = method.params.iter().map(String::as_str).collect();
                let function = self.function(
                    Spec {
                        name: format!("{}.{}", class.name(), method.name),
                        source: &method.source,
                        params: &params,
                        is_async: method.is_async,
                        this: Some(&this),
                        module: None,
                        url: false,
                    },
                    Body::Statements(&method.body),
                )?;
                self.functions[id as usize] = Some(function);
            }
            // As the native backend registers them: any method or handler of the
            // hook's name; the shutdown hooks only with `enableShutdownHooks()`.
            let shutdown = !program.bootstrap.shutdown_hooks.is_empty();
            let hooks = HOOKS
                .iter()
                .filter(|(_, _, needs_shutdown)| !needs_shutdown || shutdown)
                .filter_map(|(name, hook, _)| {
                    self.methods
                        .get(&(class.id().to_owned(), (*name).to_owned()))
                        .map(|m| lir::HookRef {
                            hook: *hook,
                            function: m.function,
                        })
                })
                .collect();
            // A provider's methods can be called by name (`useClass`); methods that
            // take an `ExecutionContext` or a `CallHandler` cannot.
            let dispatch = matches!(class, Class::Provider(_)).then(|| {
                class
                    .methods()
                    .iter()
                    .filter(|m| m.param_kinds.iter().all(|k| *k == ParamKind::Value))
                    .map(|m| lir::MethodRef {
                        name: m.name.clone(),
                        function: self.method(class.id(), &m.name),
                    })
                    .collect()
            });
            out.push(lir::Class {
                name: class.name().to_owned(),
                source: lir_source(class.source()),
                fields,
                hooks,
                dispatch,
            });
        }
        Ok(out)
    }

    /// A zero-parameter function that returns `value` (an initializer, a `useValue`, a
    /// module argument, a metadata value), seeing the arguments of `module` if given.
    fn value_function(
        &mut self,
        name: String,
        source: &Source,
        value: &Expr,
        module: Option<usize>,
    ) -> Result<lir::FuncId, String> {
        let function = self.function(
            Spec {
                name,
                source,
                params: &[],
                is_async: false,
                this: None,
                module,
                url: false,
            },
            Body::Return(value),
        )?;
        Ok(self.add(function))
    }

    fn values(&mut self) -> Result<Vec<lir::FuncId>, String> {
        let (wiring, program) = (self.wiring, self.program);
        let mut out = Vec::new();
        for &(m, e) in &wiring.values {
            let crate::ir::ProviderEntry::UseValue { value, source, .. } =
                &program.modules[m].providers[e]
            else {
                return Err("a value provider is not `useValue`".to_owned());
            };
            out.push(self.value_function("useValue".to_owned(), source, value, Some(m))?);
        }
        Ok(out)
    }

    fn factories(&mut self) -> Result<Vec<lir::FuncId>, String> {
        let (wiring, program) = (self.wiring, self.program);
        let mut out = Vec::new();
        for &(m, e) in &wiring.factories {
            let crate::ir::ProviderEntry::UseFactory {
                factory, source, ..
            } = &program.modules[m].providers[e]
            else {
                return Err("a factory provider is not `useFactory`".to_owned());
            };
            let params: Vec<&str> = factory.params.iter().map(String::as_str).collect();
            let function = self.function(
                Spec {
                    name: "useFactory".to_owned(),
                    source,
                    params: &params,
                    is_async: factory.is_async,
                    this: None,
                    module: Some(m),
                    url: false,
                },
                Body::Statements(&factory.body),
            )?;
            out.push(self.add(function));
        }
        Ok(out)
    }

    fn metadata(
        &mut self,
        entries: &[MetadataEntry],
        source: &Source,
    ) -> Result<Vec<lir::Metadata>, String> {
        let mut out = Vec::new();
        for entry in entries {
            out.push(lir::Metadata {
                key: meta_key(&entry.key),
                value: self.value_function("metadata".to_owned(), source, &entry.value, None)?,
            });
        }
        Ok(out)
    }

    /// `app.useGlobalPipes()` (the only global enhancers LIR 1 has).
    fn global_pipes(&self) -> Vec<lir::Enhancer> {
        self.program
            .bootstrap
            .globals
            .iter()
            .filter(|g| g.kind == EnhancerKind::Pipe)
            .filter_map(|g| pipe(&g.enhancer))
            .collect()
    }

    fn routes(&mut self, module_order: &[usize]) -> Result<Vec<lir::Route>, String> {
        let (wiring, program) = (self.wiring, self.program);
        let mapped = mapped_routes(
            wiring,
            module_order,
            program.bootstrap.global_prefix.as_ref(),
        );
        let global_pipes = self.global_pipes();
        let mut out = Vec::new();
        for route in mapped {
            let controller = route.controller;
            let r = route.route;
            let mut params = Vec::new();
            // `Object.keys(ROUTE_ARGS_METADATA)`: the last parameter first.
            for (index, param) in r.params.iter().enumerate().rev() {
                // Global, controller and handler pipes, then the parameter's own;
                // none for `@Headers()`, which Nest does not pipe.
                let pipes = if param.decorator == ParamDecorator::Headers {
                    Vec::new()
                } else {
                    global_pipes
                        .iter()
                        .cloned()
                        .chain(
                            controller
                                .pipes
                                .iter()
                                .chain(&r.pipes)
                                .chain(&param.pipes)
                                .filter_map(pipe),
                        )
                        .collect()
                };
                let key = param.key.clone();
                let (extract, param_type) = match param.decorator {
                    ParamDecorator::Param => (
                        lir::Extract::Param { name: key.clone() },
                        lir::ParamType::Param,
                    ),
                    ParamDecorator::Query => (
                        lir::Extract::Query { name: key.clone() },
                        lir::ParamType::Query,
                    ),
                    ParamDecorator::Body => (
                        lir::Extract::Body { name: key.clone() },
                        lir::ParamType::Body,
                    ),
                    // `req.headers[data.toLowerCase()]`
                    ParamDecorator::Headers => (
                        match &key {
                            Some(name) => lir::Extract::Header {
                                name: name.to_ascii_lowercase(),
                            },
                            None => lir::Extract::Headers,
                        },
                        lir::ParamType::Headers,
                    ),
                };
                let metatype = match &param.metatype {
                    Metatype::Undefined => lir::Metatype::Undefined,
                    Metatype::Global { name } => lir::Metatype::Global { name: name.clone() },
                    Metatype::Class { id } => lir::Metatype::Dto {
                        index: program
                            .dtos
                            .iter()
                            .position(|d| &d.id == id)
                            .ok_or_else(|| format!("unknown DTO `{id}`"))?
                            as u32,
                    },
                };
                params.push(lir::Param {
                    index: index as u32,
                    extract,
                    param_type,
                    data: key,
                    metatype,
                    pipes,
                });
            }
            out.push(lir::Route {
                method: match r.http_method {
                    HttpMethod::Get => lir::HttpMethod::Get,
                    HttpMethod::Post => lir::HttpMethod::Post,
                    HttpMethod::Put => lir::HttpMethod::Put,
                    HttpMethod::Patch => lir::HttpMethod::Patch,
                    HttpMethod::Delete => lir::HttpMethod::Delete,
                },
                path: route.path.clone(),
                status: route.status,
                headers: route
                    .headers
                    .iter()
                    .map(|(name, value)| lir::Header {
                        name: name.clone(),
                        value: value.clone(),
                    })
                    .collect(),
                module: route.module as u32,
                class: route.class as u32,
                handler: self.method(&controller.id, &r.handler),
                class_name: controller.name.clone(),
                handler_name: r.handler.clone(),
                class_metadata: self.metadata(&controller.metadata, &controller.source)?,
                handler_metadata: self.metadata(&r.metadata, &r.source)?,
                params,
                arity: r.params.len() as u32,
            });
        }
        Ok(out)
    }

    fn bootstrap(&mut self) -> Result<lir::Bootstrap, String> {
        let b = &self.program.bootstrap;
        let after_listen = if b.after_listen.is_empty() {
            None
        } else {
            let function = self.function(
                Spec {
                    name: "bootstrap".to_owned(),
                    source: &b.source,
                    params: &[],
                    is_async: false,
                    this: None,
                    module: None,
                    url: true,
                },
                Body::Statements(&b.after_listen),
            )?;
            Some(self.add(function))
        };
        Ok(lir::Bootstrap {
            port: match &b.port {
                PortExpr::Fixed { value } => lir::Port::Fixed { value: *value },
                PortExpr::Env {
                    name,
                    default,
                    fallback,
                } => lir::Port::Env {
                    name: name.clone(),
                    default: *default,
                    empty_falls_back: *fallback == Fallback::Falsy,
                },
            },
            global_prefix: b.global_prefix.as_ref().and_then(|prefix| {
                // `normalizePrefix`: a leading slash, no trailing one; `''` mounts nothing.
                let normalized = normalize_prefix(&prefix.prefix);
                (!normalized.is_empty()).then(|| lir::GlobalPrefix {
                    prefix: normalized,
                    excluded: prefix.exclude.iter().map(|r| r.mount.clone()).collect(),
                })
            }),
            shutdown_signals: (!b.shutdown_hooks.is_empty())
                .then(|| shutdown_signals(&b.shutdown_hooks)),
            after_listen,
        })
    }

    /// Lowers one body.
    fn function(&mut self, spec: Spec<'_, 'a>, body: Body<'_>) -> Result<lir::Function, String> {
        let mut builder = Builder {
            lowering: self,
            source: spec.source,
            this: spec.this,
            module: spec.module,
            is_async: spec.is_async,
            in_closure: false,
            locals: 0,
            scopes: vec![Vec::new()],
            closures: Vec::new(),
            url: None,
        };
        for param in spec.params {
            let slot = builder.slot();
            builder.bind(param, Binding::Slot(slot));
        }
        // `after_listen` gets the URL `await app.getUrl()` resolves to.
        if spec.url {
            builder.url = Some(builder.slot());
        }
        let mut code = Vec::new();
        match body {
            Body::Statements(statements) => builder.statements(statements, &mut code)?,
            Body::Return(value) => {
                builder.expr(value, &mut code)?;
                code.push(lir::Op::Return);
            }
        }
        let (locals, closures) = (builder.locals, builder.closures);
        Ok(lir::Function {
            name: spec.name,
            source: lir_source(spec.source),
            params: spec.params.len() as u32 + u32::from(spec.url),
            locals,
            is_async: spec.is_async,
            class: spec.this.map(|t| t.index),
            code,
            closures,
        })
    }
}

/// What a function is, besides its body.
struct Spec<'s, 'a> {
    /// `Class.method`, for messages.
    name: String,
    source: &'s Source,
    params: &'s [&'s str],
    is_async: bool,
    this: Option<&'s ThisClass<'a>>,
    /// The dynamic module whose arguments the body sees.
    module: Option<usize>,
    /// Whether the function gets the application's URL (`after_listen`).
    url: bool,
}

enum Body<'b> {
    Statements(&'b [Stmt]),
    /// `return value;`
    Return(&'b Expr),
}

/// The class whose method is being lowered.
struct ThisClass<'a> {
    index: u32,
    class: Class<'a>,
    /// The instance's fields, by index.
    fields: Vec<String>,
}

#[derive(Clone, Copy)]
enum Binding {
    Slot(u32),
    Closure(u32),
    Global(u32),
}

/// Lowers the statements of one function.
struct Builder<'l, 'a> {
    lowering: &'l mut Lowering<'a>,
    source: &'l Source,
    this: Option<&'l ThisClass<'a>>,
    module: Option<usize>,
    is_async: bool,
    in_closure: bool,
    locals: u32,
    scopes: Vec<Vec<(String, Binding)>>,
    closures: Vec<lir::Closure>,
    /// The slot of `after_listen`'s URL.
    url: Option<u32>,
}

impl Builder<'_, '_> {
    fn slot(&mut self) -> u32 {
        self.locals += 1;
        self.locals - 1
    }

    fn bind(&mut self, name: &str, binding: Binding) {
        self.scopes
            .last_mut()
            .expect("a function has a scope")
            .push((name.to_owned(), binding));
    }

    fn lookup(&self, name: &str) -> Option<Binding> {
        for scope in self.scopes.iter().rev() {
            if let Some((_, binding)) = scope.iter().rev().find(|(n, _)| n == name) {
                return Some(*binding);
            }
        }
        let module = self.module?;
        self.lowering
            .globals
            .get(&(module, name.to_owned()))
            .map(|&index| Binding::Global(index))
    }

    fn unsupported(&mut self, what: &str) {
        let diagnostic = diagnostic(
            self.source,
            format!("{what} is not supported in engine mode yet"),
        );
        self.lowering.diagnostics.push(diagnostic);
    }

    fn scoped(&mut self, body: &[Stmt], code: &mut Vec<lir::Op>) -> Result<(), String> {
        self.scopes.push(Vec::new());
        let result = self.statements(body, code);
        self.scopes.pop();
        result
    }

    fn statements(&mut self, body: &[Stmt], code: &mut Vec<lir::Op>) -> Result<(), String> {
        use lir::Op;
        for statement in body {
            match statement {
                Stmt::Const {
                    name,
                    value: Expr::Arrow { params, body },
                } => {
                    let closure = self.closure(params, body)?;
                    self.bind(name, Binding::Closure(closure));
                }
                Stmt::Const { name, value } => {
                    self.expr(value, code)?;
                    let slot = self.slot();
                    code.push(Op::Store { slot });
                    self.bind(name, Binding::Slot(slot));
                }
                Stmt::Let { name, value } => {
                    match value {
                        Some(value) => self.expr(value, code)?,
                        None => code.push(Op::Undefined),
                    }
                    let slot = self.slot();
                    code.push(Op::Store { slot });
                    self.bind(name, Binding::Slot(slot));
                }
                Stmt::Expression { value } => {
                    self.expr(value, code)?;
                    code.push(Op::Pop);
                }
                Stmt::Return { value } => {
                    match value {
                        Some(value) => self.expr(value, code)?,
                        None => code.push(Op::Undefined),
                    }
                    code.push(Op::Return);
                }
                Stmt::If {
                    test,
                    then,
                    otherwise,
                } => {
                    self.expr(test, code)?;
                    let mut then_code = Vec::new();
                    self.scoped(then, &mut then_code)?;
                    let mut otherwise_code = Vec::new();
                    self.scoped(otherwise, &mut otherwise_code)?;
                    code.push(Op::If {
                        then: then_code,
                        otherwise: otherwise_code,
                    });
                }
                Stmt::Block { body } => self.scoped(body, code)?,
                Stmt::ThrowError { name, message } => code.push(Op::ThrowError {
                    message: format!("{name}: {message}"),
                }),
                Stmt::Throw {
                    exception,
                    args,
                    status,
                } => {
                    if exception == "HttpException" {
                        let status = status.ok_or("`HttpException` without a constant status")?;
                        // Only the response and the options are read (the status is
                        // the constant).
                        match args.first() {
                            Some(response) => self.expr(response, code)?,
                            None => code.push(Op::Undefined),
                        }
                        let options = args.get(2);
                        if let Some(options) = options {
                            self.expr(options, code)?;
                        }
                        code.push(Op::ThrowHttp {
                            status,
                            options: options.is_some(),
                        });
                    } else {
                        let (status, description) = builtin_exception(exception)
                            .ok_or_else(|| format!("unknown exception class `{exception}`"))?;
                        for arg in args {
                            self.expr(arg, code)?;
                        }
                        code.push(Op::ThrowBuiltin {
                            status,
                            description: description.to_owned(),
                            argc: args.len() as u32,
                        });
                    }
                }
            }
        }
        Ok(())
    }

    /// An arrow function: its parameters are new slots of the function.
    fn closure(&mut self, params: &[String], body: &[Stmt]) -> Result<u32, String> {
        self.scopes.push(Vec::new());
        let slots: Vec<u32> = params
            .iter()
            .map(|name| {
                let slot = self.slot();
                self.bind(name, Binding::Slot(slot));
                slot
            })
            .collect();
        let was_in_closure = std::mem::replace(&mut self.in_closure, true);
        let mut code = Vec::new();
        let result = self.statements(body, &mut code);
        self.in_closure = was_in_closure;
        self.scopes.pop();
        result?;
        self.closures.push(lir::Closure {
            params: slots,
            code,
        });
        Ok((self.closures.len() - 1) as u32)
    }

    fn this(&self) -> Result<&ThisClass<'_>, String> {
        self.this
            .ok_or_else(|| "`this` outside a method".to_owned())
    }

    fn field(&self, name: &str) -> Result<u32, String> {
        let this = self.this()?;
        this.fields
            .iter()
            .position(|f| f == name)
            .map(|i| i as u32)
            .ok_or_else(|| format!("`this.{name}` is not a field of `{}`", this.class.name()))
    }

    /// Dependency `name` of `this`: its index and how the class holds it.
    fn dep(&self, name: &str) -> Result<(u32, Shape), String> {
        let this = self.this()?;
        let index = this
            .class
            .deps()
            .iter()
            .position(|d| d.name == name)
            .ok_or_else(|| {
                format!(
                    "`this.{name}` is not a dependency of `{}`",
                    this.class.name()
                )
            })?;
        Ok((
            index as u32,
            self.lowering.shapes[this.index as usize][index],
        ))
    }

    fn exprs(&mut self, list: &[Expr], code: &mut Vec<lir::Op>) -> Result<(), String> {
        for e in list {
            self.expr(e, code)?;
        }
        Ok(())
    }

    /// Code that pushes the value of `e`.
    fn expr(&mut self, e: &Expr, code: &mut Vec<lir::Op>) -> Result<(), String> {
        use lir::Op;
        match e {
            Expr::Undefined => code.push(Op::Undefined),
            Expr::Null => code.push(Op::Null),
            Expr::Bool { value } => code.push(Op::Bool { value: *value }),
            Expr::Number { value } => code.push(Op::Number {
                value: number_literal(value)?,
            }),
            Expr::String { value } => code.push(Op::String {
                value: value.clone(),
            }),
            Expr::Local { name } => match self.lookup(name) {
                Some(Binding::Slot(slot)) => code.push(Op::Load { slot }),
                Some(Binding::Global(index)) => code.push(Op::LoadGlobal { index }),
                Some(Binding::Closure(_)) => {
                    self.unsupported("an arrow function used as a value");
                    code.push(Op::Undefined);
                }
                None => return Err(format!("unknown local `{name}`")),
            },
            Expr::Field { name } => {
                let field = self.field(name)?;
                code.push(Op::GetField { field });
            }
            Expr::Member { object, property } => {
                self.expr(object, code)?;
                code.push(Op::Get {
                    key: property.clone(),
                });
            }
            Expr::Template { quasis, values } => {
                if quasis.len() != values.len() + 1 {
                    return Err("a template literal needs one more quasi than values".to_owned());
                }
                self.exprs(values, code)?;
                code.push(Op::Template {
                    quasis: quasis.clone(),
                });
            }
            Expr::Binary { op, left, right } => {
                self.expr(left, code)?;
                self.expr(right, code)?;
                code.push(Op::Binary {
                    operator: binary(*op),
                });
            }
            Expr::Logical { op, left, right } => {
                self.expr(left, code)?;
                let mut right_code = Vec::new();
                self.expr(right, &mut right_code)?;
                code.push(match op {
                    LogicalOp::And => Op::And { right: right_code },
                    LogicalOp::Or => Op::Or { right: right_code },
                    LogicalOp::Nullish => Op::Nullish { right: right_code },
                });
            }
            Expr::Unary { op, operand } => {
                self.expr(operand, code)?;
                code.push(match op {
                    UnaryOp::Not => Op::Not,
                    UnaryOp::Minus => Op::Negate,
                    UnaryOp::Plus => Op::ToNumber,
                });
            }
            Expr::Conditional {
                test,
                then,
                otherwise,
            } => {
                self.expr(test, code)?;
                let mut then_code = Vec::new();
                self.expr(then, &mut then_code)?;
                let mut otherwise_code = Vec::new();
                self.expr(otherwise, &mut otherwise_code)?;
                code.push(Op::If {
                    then: then_code,
                    otherwise: otherwise_code,
                });
            }
            Expr::Array { items } => {
                self.exprs(items, code)?;
                code.push(Op::Array {
                    count: items.len() as u32,
                });
            }
            Expr::Object { properties } => {
                let mut entries = Vec::new();
                for property in properties {
                    match property {
                        Property::Property { key, value } => {
                            self.expr(value, code)?;
                            entries.push(lir::ObjectEntry::Property { key: key.clone() });
                        }
                        Property::Spread { value } => {
                            self.expr(value, code)?;
                            entries.push(lir::ObjectEntry::Spread);
                        }
                    }
                }
                code.push(Op::Object { entries });
            }
            Expr::Call { callee, args } => self.global(*callee, args, code)?,
            Expr::MethodCall {
                receiver,
                class,
                method,
                args,
            } => self.method_call(receiver, class.as_deref(), method, args, code)?,
            Expr::ArrayCall {
                method,
                object,
                args,
                callee,
            } => {
                self.expr(object, code)?;
                let name = match method {
                    ArrayMethod::Push => "push",
                    ArrayMethod::Find => "find",
                    ArrayMethod::FindIndex => "findIndex",
                    ArrayMethod::Filter => "filter",
                    ArrayMethod::Map => "map",
                    ArrayMethod::Some => "some",
                };
                // Reading `object.push` throws for `null` and `undefined` before the
                // arguments are evaluated.
                code.push(Op::MethodOf {
                    method: name.to_owned(),
                });
                let iterate = match method {
                    ArrayMethod::Push => {
                        self.exprs(args, code)?;
                        code.push(Op::Push {
                            callee: callee.clone(),
                            argc: args.len() as u32,
                        });
                        return Ok(());
                    }
                    ArrayMethod::Find => lir::ArrayMethod::Find,
                    ArrayMethod::FindIndex => lir::ArrayMethod::FindIndex,
                    ArrayMethod::Filter => lir::ArrayMethod::Filter,
                    ArrayMethod::Map => lir::ArrayMethod::Map,
                    ArrayMethod::Some => lir::ArrayMethod::Some,
                };
                let [callback] = args.as_slice() else {
                    return Err(format!("`{callee}` takes one callback"));
                };
                let closure = match callback {
                    Expr::Arrow { params, body } => self.closure(params, body)?,
                    Expr::Local { name } => match self.lookup(name) {
                        Some(Binding::Closure(closure)) => closure,
                        _ => {
                            self.unsupported("a callback that is not an arrow function");
                            return Ok(());
                        }
                    },
                    _ => {
                        self.unsupported("a callback that is not an arrow function");
                        return Ok(());
                    }
                };
                code.push(Op::Iterate {
                    method: iterate,
                    callee: callee.clone(),
                    closure,
                });
            }
            Expr::Arrow { .. } => {
                self.unsupported("an arrow function used as a value");
                code.push(Op::Undefined);
            }
            Expr::Assign { target, op, value } => self.assign(target, *op, value, code)?,
            Expr::Update { target, op, prefix } => {
                let delta = match op {
                    UpdateOp::Increment => 1.0,
                    UpdateOp::Decrement => -1.0,
                };
                let update = Op::Update {
                    delta,
                    prefix: *prefix,
                };
                match target {
                    Target::Local { name } => {
                        let slot = self.local_slot(name)?;
                        code.extend([Op::Load { slot }, update, Op::Store { slot }]);
                    }
                    Target::Field { name } => {
                        let field = self.field(name)?;
                        code.extend([Op::GetField { field }, update, Op::SetField { field }]);
                    }
                    Target::Member { object, property } => {
                        self.expr(object, code)?;
                        let (o, new) = (self.slot(), self.slot());
                        code.extend([
                            Op::Store { slot: o },
                            Op::Load { slot: o },
                            Op::Get {
                                key: property.clone(),
                            },
                            update,
                            Op::Store { slot: new },
                            Op::Load { slot: o },
                            Op::Load { slot: new },
                            Op::Set {
                                key: property.clone(),
                            },
                        ]);
                    }
                }
            }
            Expr::Await { value } => {
                if !self.is_async || self.in_closure {
                    return Err("`await` outside an async function".to_owned());
                }
                self.expr(value, code)?;
                code.push(Op::Await);
            }
            Expr::LocalCall { name, args } => {
                let Some(Binding::Closure(closure)) = self.lookup(name) else {
                    return Err(format!("`{name}` is not a local arrow function"));
                };
                self.exprs(args, code)?;
                code.push(Op::CallClosure {
                    closure,
                    argc: args.len() as u32,
                });
            }
            Expr::AppUrl => {
                let slot = self.url.ok_or("`app.getUrl()` outside `bootstrap()`")?;
                code.push(Op::Load { slot });
            }
            Expr::Delay { ms } => {
                self.expr(ms, code)?;
                code.push(Op::Delay);
            }
            Expr::ContextRequest { .. } => {
                self.unsupported("`context.switchToHttp().getRequest()`");
                code.push(Op::Undefined);
            }
            Expr::ContextName { .. } => {
                self.unsupported("`context.getClass()` and `context.getHandler()`");
                code.push(Op::Undefined);
            }
            Expr::Reflect { .. } => {
                self.unsupported("`Reflector`");
                code.push(Op::Undefined);
            }
            Expr::RequestQuery { .. } => {
                self.unsupported("`request.query`");
                code.push(Op::Undefined);
            }
            Expr::Handle { .. } => {
                self.unsupported("`next.handle()`");
                code.push(Op::Undefined);
            }
            Expr::RxPipe { .. } => {
                self.unsupported("RxJS `pipe()`");
                code.push(Op::Undefined);
            }
            Expr::New { .. } | Expr::This => {
                self.unsupported("a class created with `new`");
                code.push(Op::Undefined);
            }
        }
        Ok(())
    }

    fn local_slot(&self, name: &str) -> Result<u32, String> {
        match self.lookup(name) {
            Some(Binding::Slot(slot)) => Ok(slot),
            _ => Err(format!("`{name}` is not an assignable local")),
        }
    }

    /// `target op= value`: the target's old value is read before `value` runs; the
    /// expression's value is what was stored.
    fn assign(
        &mut self,
        target: &Target,
        op: AssignOp,
        value: &Expr,
        code: &mut Vec<lir::Op>,
    ) -> Result<(), String> {
        use lir::Op;
        let combine = match op {
            AssignOp::Assign => None,
            AssignOp::Add => Some(lir::BinaryOp::Add),
            AssignOp::Subtract => Some(lir::BinaryOp::Subtract),
        };
        match target {
            Target::Local { name } => {
                let slot = self.local_slot(name)?;
                if combine.is_some() {
                    code.push(Op::Load { slot });
                }
                self.expr(value, code)?;
                if let Some(operator) = combine {
                    code.push(Op::Binary { operator });
                }
                code.extend([Op::Dup, Op::Store { slot }]);
            }
            Target::Field { name } => {
                let field = self.field(name)?;
                if combine.is_some() {
                    code.push(Op::GetField { field });
                }
                self.expr(value, code)?;
                if let Some(operator) = combine {
                    code.push(Op::Binary { operator });
                }
                code.extend([Op::Dup, Op::SetField { field }]);
            }
            Target::Member { object, property } => {
                self.expr(object, code)?;
                let (o, v) = (self.slot(), self.slot());
                code.push(Op::Store { slot: o });
                if combine.is_some() {
                    code.extend([
                        Op::Load { slot: o },
                        Op::Get {
                            key: property.clone(),
                        },
                    ]);
                }
                self.expr(value, code)?;
                if let Some(operator) = combine {
                    code.push(Op::Binary { operator });
                }
                code.extend([
                    Op::Store { slot: v },
                    Op::Load { slot: o },
                    Op::Load { slot: v },
                    Op::Set {
                        key: property.clone(),
                    },
                    Op::Load { slot: v },
                ]);
            }
        }
        Ok(())
    }

    /// A global function, with exactly the arguments it reads (others are not
    /// evaluated, as in the native backend's lowering).
    fn global(
        &mut self,
        callee: Global,
        args: &[Expr],
        code: &mut Vec<lir::Op>,
    ) -> Result<(), String> {
        use lir::{GlobalFunction as G, Op};
        let call = |function: G, argc: u32| Op::CallGlobal { function, argc };
        match callee {
            Global::ConsoleLog | Global::ConsoleInfo | Global::ConsoleDebug => {
                self.exprs(args, code)?;
                code.push(call(G::ConsoleLog, args.len() as u32));
            }
            Global::ConsoleError | Global::ConsoleWarn => {
                self.exprs(args, code)?;
                code.push(call(G::ConsoleError, args.len() as u32));
            }
            Global::ObjectAssign => {
                self.exprs(args, code)?;
                code.push(call(G::ObjectAssign, args.len() as u32));
            }
            Global::DateNow => code.push(call(G::DateNow, 0)),
            Global::RandomUuid => code.push(call(G::RandomUuid, 0)),
            Global::String | Global::Number | Global::JsonStringify | Global::IsNaN => {
                let Some(arg) = args.first() else {
                    code.push(match callee {
                        Global::String => Op::String {
                            value: String::new(),
                        },
                        Global::Number => Op::Number { value: 0.0 },
                        Global::IsNaN => Op::Bool { value: true },
                        _ => Op::Undefined,
                    });
                    return Ok(());
                };
                self.expr(arg, code)?;
                code.push(call(
                    match callee {
                        Global::String => G::String,
                        Global::Number => G::Number,
                        Global::IsNaN => G::IsNaN,
                        _ => G::JsonStringify,
                    },
                    1,
                ));
            }
            Global::PromiseResolve | Global::PromiseAll => {
                match args.first() {
                    Some(arg) => self.expr(arg, code)?,
                    None => code.push(Op::Undefined),
                }
                code.push(call(
                    if callee == Global::PromiseAll {
                        G::PromiseAll
                    } else {
                        G::PromiseResolve
                    },
                    1,
                ));
            }
            Global::ParseInt => {
                match args.first() {
                    Some(arg) => self.expr(arg, code)?,
                    None => code.push(Op::Undefined),
                }
                // The frontend allows no radix or the literal 10.
                code.push(call(
                    G::ParseInt {
                        radix_ten: args.len() > 1,
                    },
                    1,
                ));
            }
        }
        Ok(())
    }

    fn method_call(
        &mut self,
        receiver: &Receiver,
        class: Option<&str>,
        method: &str,
        args: &[Expr],
        code: &mut Vec<lir::Op>,
    ) -> Result<(), String> {
        use lir::Op;
        if let Receiver::Dependency { name } = receiver {
            let (dep, shape) = self.dep(name)?;
            if class.is_none() || shape == Shape::Dynamic {
                // Through a token: whatever class the provider is, or `undefined`,
                // gets the call by name.
                self.exprs(args, code)?;
                code.push(Op::CallByName {
                    dep,
                    method: method.to_owned(),
                    callee: format!("this.{name}.{method}"),
                    argc: args.len() as u32,
                });
                return Ok(());
            }
        }
        let class = class.ok_or_else(|| format!("`this.{method}()` needs its class"))?;
        let function = self
            .lowering
            .methods
            .get(&(class.to_owned(), method.to_owned()))
            .ok_or_else(|| format!("unknown method `{method}` of `{class}`"))?
            .function;
        let declared = self
            .lowering
            .wiring
            .classes
            .iter()
            .find(|c| c.id() == class)
            .and_then(|c| c.methods().iter().find(|m| m.name == method));
        if declared.is_some_and(|m| m.param_kinds.iter().any(|k| *k != ParamKind::Value)) {
            self.unsupported("a method that takes an `ExecutionContext` or a `CallHandler`");
        }
        let receiver = match receiver {
            Receiver::This => lir::Receiver::This,
            Receiver::Dependency { name } => lir::Receiver::Dep {
                index: self.dep(name)?.0,
            },
        };
        self.exprs(args, code)?;
        code.push(Op::Call {
            function,
            receiver,
            argc: args.len() as u32,
        });
        Ok(())
    }
}

fn pipe(enhancer: &Enhancer) -> Option<lir::Enhancer> {
    match enhancer {
        Enhancer::ParsePipe { pipe } => Some(lir::Enhancer::ParsePipe {
            pipe: match pipe {
                Pipe::ParseIntPipe => lir::ParsePipe::Int,
                Pipe::ParseFloatPipe => lir::ParsePipe::Float,
                Pipe::ParseBoolPipe => lir::ParsePipe::Bool,
            },
        }),
        _ => None,
    }
}

fn binary(op: BinaryOp) -> lir::BinaryOp {
    match op {
        BinaryOp::Add => lir::BinaryOp::Add,
        BinaryOp::Subtract => lir::BinaryOp::Subtract,
        BinaryOp::Multiply => lir::BinaryOp::Multiply,
        BinaryOp::Divide => lir::BinaryOp::Divide,
        BinaryOp::Remainder => lir::BinaryOp::Remainder,
        BinaryOp::StrictEquals => lir::BinaryOp::StrictEquals,
        BinaryOp::StrictNotEquals => lir::BinaryOp::StrictNotEquals,
        BinaryOp::Less => lir::BinaryOp::Less,
        BinaryOp::LessOrEqual => lir::BinaryOp::LessOrEqual,
        BinaryOp::Greater => lir::BinaryOp::Greater,
        BinaryOp::GreaterOrEqual => lir::BinaryOp::GreaterOrEqual,
    }
}

/// `String(n)` of a number literal, as an `f64`.
fn number_literal(text: &str) -> Result<f64, String> {
    match text {
        "NaN" => Ok(f64::NAN),
        "Infinity" => Ok(f64::INFINITY),
        "-Infinity" => Ok(f64::NEG_INFINITY),
        _ => text
            .parse()
            .map_err(|_| format!("invalid number literal {text:?}")),
    }
}

fn rule(rule: &crate::ir::Rule) -> lir::Rule {
    use crate::ir::Rule as R;
    match rule {
        R::IsString => lir::Rule::IsString,
        R::IsInt => lir::Rule::IsInt,
        R::IsNumber => lir::Rule::IsNumber,
        R::IsBoolean => lir::Rule::IsBoolean,
        R::IsNotEmpty => lir::Rule::IsNotEmpty,
        R::IsOptional => lir::Rule::IsOptional,
        R::Min { value } => lir::Rule::Min { value: *value },
        R::Max { value } => lir::Rule::Max { value: *value },
        R::Length { min, max } => lir::Rule::Length {
            min: *min,
            max: *max,
        },
    }
}

fn lir_source(source: &Source) -> lir::Source {
    lir::Source {
        file: source.file.clone(),
        line: source.line,
        column: source.column,
    }
}

fn token(token: &di::Token) -> lir::Token {
    match token {
        di::Token::Class(index) => lir::Token::Class {
            index: *index as u32,
        },
        di::Token::Name(value) => lir::Token::Name {
            value: value.clone(),
        },
        di::Token::Symbol(index) => lir::Token::Symbol {
            index: *index as u32,
        },
        di::Token::Undefined => lir::Token::Undefined,
        di::Token::Global(name) => lir::Token::Global { name: name.clone() },
        di::Token::Builtin(name) => lir::Token::Builtin { name: name.clone() },
    }
}

fn dep(dep: &di::Dep) -> lir::Dep {
    lir::Dep {
        token: token(&dep.token),
        optional: dep.optional,
        key: dep.key.clone(),
    }
}

fn entry<T, U>(entry: &Entry<T>, f: impl Fn(&T) -> U) -> Option<U> {
    match entry {
        Entry::Defined(item) => Some(f(item)),
        Entry::Undefined => None,
    }
}

/// The container's graph as data.
fn graph(graph: &di::Graph) -> lir::Graph {
    lir::Graph {
        classes: graph
            .classes
            .iter()
            .map(|c| lir::ClassDef {
                name: c.name.clone(),
                deps: c.deps.iter().map(dep).collect(),
            })
            .collect(),
        modules: graph
            .modules
            .iter()
            .map(|m| lir::ModuleDef {
                name: m.name.clone(),
                metatype: m.metatype.clone(),
                global: m.global,
                imports: m.imports.iter().map(|e| entry(e, |&i| i as u32)).collect(),
                dynamic_imports: m.dynamic_imports as u32,
                providers: m
                    .providers
                    .iter()
                    .map(|e| {
                        entry(e, |def| lir::ProviderDef {
                            token: token(&def.token),
                            provide: match &def.provide {
                                di::Provide::Class(c) => lir::Provide::Class { class: *c as u32 },
                                di::Provide::Value(v) => lir::Provide::Value { value: *v as u32 },
                                di::Provide::Factory { factory, inject } => lir::Provide::Factory {
                                    factory: *factory as u32,
                                    inject: inject.iter().map(dep).collect(),
                                },
                                di::Provide::Existing(t) => {
                                    lir::Provide::Existing { token: token(t) }
                                }
                            },
                        })
                    })
                    .collect(),
                controllers: m
                    .controllers
                    .iter()
                    .map(|e| entry(e, |&i| i as u32))
                    .collect(),
                exports: m
                    .exports
                    .iter()
                    .map(|e| {
                        entry(e, |export| match export {
                            di::Export::Token(t) => lir::Export::Token { token: token(t) },
                            di::Export::Module(m) => lir::Export::Module { module: *m as u32 },
                        })
                    })
                    .collect(),
                injectables: m.injectables.iter().map(|&i| i as u32).collect(),
                enhancers: m.enhancers.iter().map(|&i| i as u32).collect(),
            })
            .collect(),
        symbols: graph.symbols.clone(),
    }
}
