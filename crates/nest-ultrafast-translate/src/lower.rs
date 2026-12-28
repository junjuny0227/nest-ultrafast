//! Lowering: the IR, with Nest's semantics applied, as a [`lir::Program`].
//!
//! This is the one place that decides what a Nest application does: which routes in
//! which order, which class is a controller of which module, which methods are
//! lifecycle hooks, how a parameter is read, what each statement of a body computes
//! and in which order. Backends only carry the result out: the engine interprets the
//! program, and the native backend ([`crate::codegen`]) prints Rust from it.
//!
//! LIR covers everything the translator supports: guards, interceptors and pipes
//! (with the `ExecutionContext`, `Reflector`, `next.handle()` and RxJS operators their
//! methods use), entities created with `new`, and the supported packages (through their
//! registry, [`crate::packages`]). What it cannot express is reported as a located
//! `NU0011` diagnostic ([`LOWERING_CODE`]) instead of being left out: neither backend
//! ever behaves differently from what the source says, and one never quietly falls
//! back to the other.

use std::collections::HashMap;

use nest_ultrafast_lir as lir;
use nest_ultrafast_runtime::di::{self, Entry};

use crate::{
    ir::{
        ArrayItem, ArrayMethod, AssignOp, BinaryOp, CaughtRead, DepKind, Enhancer, EnhancerKind,
        Entity, Expr, Fallback, Global, HttpMethod, InstanceTarget, LogicalOp, MetadataEntry,
        Metatype, ParamDecorator, ParamKind, Pipe, PortExpr, Program, Property, Receiver,
        ReflectMethod, ReflectTarget, ResponseUse, RxOperatorKind, RxSourceKind, Source, Stmt,
        Target, UnaryOp, UpdateOp,
    },
    nest::{builtin_exception, mapped_routes, meta_key, normalize_prefix, shutdown_signals},
    wiring::{Class, Diagnostic, Shape, Wiring},
};

/// The diagnostic code of a bootstrap form that is not supported (docs/diagnostics.md).
const BOOTSTRAP_CODE: &str = "NU0006";

/// The diagnostic code of what the lowering cannot express yet (docs/diagnostics.md).
pub const LOWERING_CODE: &str = "NU0011";

const LOWERING_HELP: &str = "nest-ultrafast lowers an application once for both backends (the native build and `--engine`), and this has no lowering yet";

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
/// the lowering cannot express (for either backend); `Err` is a translator bug.
pub fn lower(program: &Program) -> Result<Result<lir::Program, Vec<Diagnostic>>, String> {
    let wiring = Wiring::new(program)?;
    let plan = wiring
        .plan()
        .map_err(|found| format!("the wiring is invalid: {}", found[0].message))?;
    let shapes = wiring
        .shapes(&plan)
        .map_err(|found| format!("the providers cannot be translated: {}", found[0].message))?;

    let packages = crate::packages::used(program);
    let mut lowering = Lowering {
        program,
        wiring: &wiring,
        shapes: &shapes,
        methods: HashMap::new(),
        functions: Vec::new(),
        globals: HashMap::new(),
        scope: program
            .scope
            .iter()
            .enumerate()
            .map(|(i, value)| (value.id.clone(), i as u32))
            .collect(),
        helpers: HashMap::new(),
        instances: new_instances(program),
        packages: packages.iter().map(|p| p.specifier()).collect(),
        diagnostics: Vec::new(),
    };
    lowering.declare_methods();
    lowering.declare_helpers();
    let classes = lowering.classes()?;
    lowering.helper_bodies()?;
    let mut scope = Vec::new();
    for value in &program.scope {
        scope.push(lowering.value_function(
            value.name.clone(),
            &value.source,
            &value.value,
            None,
        )?);
    }
    let entities = lowering.entities()?;
    let schemas = lowering.schemas()?;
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
    let gateways = lowering.gateways(&plan.modules)?;
    let mut bootstrap = lowering.bootstrap(&plan.modules)?;
    let mut diagnostics = std::mem::take(&mut lowering.diagnostics);
    // What the packages contribute, from their registry.
    let class_index = |id: &str| wiring.class_index(id);
    let mut lir_packages = Vec::new();
    for package in &packages {
        lir_packages.push(lir::Package {
            specifier: package.specifier().to_owned(),
            data: package.data(program, &class_index)?,
        });
    }
    let package_index = |specifier: &str| -> Result<u32, String> {
        packages
            .iter()
            .position(|p| p.specifier() == specifier)
            .map(|i| i as u32)
            .ok_or_else(|| format!("{specifier} is not among the packages used"))
    };
    let mut package_classes = Vec::new();
    for (specifier, class) in &wiring.package_classes {
        package_classes.push(lir::PackageClass {
            package: package_index(specifier)?,
            name: class.name.clone(),
            factory: class.factory.clone(),
        });
    }
    for &m in &plan.init_modules {
        let module = &program.modules[m];
        let Some(call) = &module.package else {
            continue;
        };
        match crate::packages::support(call)?.layers(call, program) {
            Ok(Some(config)) => bootstrap.layers.push(lir::PackageLayers {
                package: package_index(&call.specifier)?,
                config,
            }),
            Ok(None) => {}
            Err(message) => diagnostics.push(diagnostic(&module.source, message)),
        }
    }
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
        scope,
        values,
        factories,
        entities,
        schemas,
        instances: lowering
            .instances
            .iter()
            .map(|(_, class)| {
                wiring
                    .class_index(class)
                    .map(|i| i as u32)
                    .ok_or_else(|| format!("unknown class `{class}` of `new`"))
            })
            .collect::<Result<_, _>>()?,
        packages: lir_packages,
        package_classes,
        dtos: program
            .dtos
            .iter()
            .map(|dto| lir::Dto {
                name: dto.name.clone(),
                printed: dto.printed.clone(),
                define_fields: dto.define_fields,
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
        gateway_releases: program.gateway_releases.filter(|_| !gateways.is_empty()),
        gateways,
        blob: swagger_blob(program)?,
    };
    lir::verify(&lowered).map_err(|error| format!("the lowered program is invalid: {error}"))?;
    Ok(Ok(lowered))
}

/// Routes of one method whose paths differ in parameter names at most: find-my-way
/// throws for the second, which ends the start, where Express takes the first match.
fn declared_twice(mapped: &[crate::nest::MappedRoute<'_>]) -> Vec<Diagnostic> {
    let mut seen: HashMap<(String, String), &str> = HashMap::new();
    let mut out = Vec::new();
    for route in mapped {
        let pattern: Vec<&str> = route
            .path
            .split('/')
            .map(|segment| {
                if segment.starts_with(':') {
                    ":"
                } else {
                    segment
                }
            })
            .collect();
        let method = format!("{:?}", route.route.http_method).to_uppercase();
        match seen.entry((method, pattern.join("/"))) {
            std::collections::hash_map::Entry::Vacant(entry) => {
                entry.insert(&route.path);
            }
            std::collections::hash_map::Entry::Occupied(entry) => out.push(Diagnostic {
                code: "NU0002",
                message: format!(
                    "the route `{} {}` is declared twice for Fastify's router (as `{}` before): Nest's start fails there (`Method '{}' already declared for route ...`)",
                    entry.key().0,
                    route.path,
                    entry.get(),
                    entry.key().0
                ),
                help: Some(
                    "Fastify takes one route per method and path, whatever the names of the parameters"
                        .to_owned(),
                ),
                file: route.route.source.file.clone(),
                line: route.route.source.line,
                column: route.route.source.column,
            }),
        }
    }
    out
}

/// The zstd frame of the Swagger UI files the frontend read (base64 in the IR).
fn swagger_blob(program: &Program) -> Result<Vec<u8>, String> {
    use base64::Engine;
    match program
        .bootstrap
        .swagger
        .as_ref()
        .and_then(|s| s.zstd.as_deref())
    {
        None => Ok(Vec::new()),
        Some(text) => base64::engine::general_purpose::STANDARD
            .decode(text)
            .map_err(|error| format!("the Swagger assets of the IR are not base64: {error}")),
    }
}

fn diagnostic(source: &Source, message: String) -> Diagnostic {
    Diagnostic {
        code: LOWERING_CODE,
        message,
        help: Some(LOWERING_HELP.to_owned()),
        file: source.file.clone(),
        line: source.line,
        column: source.column,
    }
}

/// Every `new X()` enhancer of the program, in the IR's order (the order the native
/// backend creates them in): the address of its IR node, and the class's IR id.
fn new_instances(program: &Program) -> Vec<(usize, String)> {
    let mut all: Vec<&Enhancer> = Vec::new();
    all.extend(program.bootstrap.globals.iter().map(|g| &g.enhancer));
    all.extend(
        program
            .modules
            .iter()
            .flat_map(|m| m.enhancers.iter().map(|e| &e.enhancer)),
    );
    for gateway in program.providers.iter().filter_map(|p| p.gateway.as_ref()) {
        all.extend(gateway.enhancers());
    }
    for controller in &program.controllers {
        all.extend(
            controller
                .guards
                .iter()
                .chain(&controller.interceptors)
                .chain(&controller.pipes),
        );
        for route in &controller.routes {
            all.extend(
                route
                    .guards
                    .iter()
                    .chain(&route.interceptors)
                    .chain(&route.pipes),
            );
            all.extend(route.params.iter().flat_map(|p| p.pipes.iter()));
        }
    }
    all.into_iter()
        .filter_map(|enhancer| match enhancer {
            Enhancer::Instance { class } => {
                Some((enhancer as *const Enhancer as usize, class.clone()))
            }
            _ => None,
        })
        .collect()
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
    /// The index of each module-level value ([`lir::Program::scope`]), by IR id.
    scope: HashMap<String, u32>,
    /// The function of each top-level function of the application, by IR id.
    helpers: HashMap<String, lir::FuncId>,
    /// The `new X()` enhancers ([`lir::Program::instances`]), by IR node.
    instances: Vec<(usize, String)>,
    /// The specifiers of the packages used ([`lir::Program::packages`]).
    packages: Vec<&'static str>,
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

    /// Reserves the top-level functions' ids, so that any body can call them.
    fn declare_helpers(&mut self) {
        for helper in &self.program.functions {
            self.helpers
                .insert(helper.id.clone(), self.functions.len() as u32);
            self.functions.push(None);
        }
    }

    /// The top-level functions: code without `this`.
    fn helper_bodies(&mut self) -> Result<(), String> {
        let program = self.program;
        for helper in &program.functions {
            let id = self.helpers[&helper.id];
            let params: Vec<&str> = helper.params.iter().map(String::as_str).collect();
            let function = self.function(
                Spec {
                    name: helper.name.clone(),
                    source: &helper.source,
                    params: &params,
                    is_async: helper.is_async,
                    this: None,
                    module: None,
                    url: false,
                    kinds: &[],
                    entity: None,
                },
                Body::Statements(&helper.body),
            )?;
            self.functions[id as usize] = Some(function);
        }
        Ok(())
    }

    /// The zod and valibot schemas (M21); a valibot transform's arrow function becomes a
    /// function without `this`.
    fn schemas(&mut self) -> Result<Vec<lir::Schema>, String> {
        let program = self.program;
        let mut out = Vec::new();
        for schema in &program.schemas {
            let tree = match &schema.tree {
                crate::ir::SchemaTree::Zod { root } => lir::SchemaTree::Zod { root: root.clone() },
                crate::ir::SchemaTree::Valibot { root } => lir::SchemaTree::Valibot {
                    root: self.valibot(root, &schema.name, &schema.source)?,
                },
            };
            out.push(lir::Schema {
                name: schema.name.clone(),
                source: lir_source(&schema.source),
                tree,
            });
        }
        Ok(out)
    }

    fn valibot(
        &mut self,
        schema: &crate::ir::ValibotSchema,
        name: &str,
        source: &Source,
    ) -> Result<lir::ValibotSchema, String> {
        use crate::ir::{ValibotAction, ValibotSchema};
        Ok(match schema {
            ValibotSchema::String => lir::ValibotSchema::String,
            ValibotSchema::Number => lir::ValibotSchema::Number,
            ValibotSchema::Object { entries } => lir::ValibotSchema::Object {
                entries: entries
                    .iter()
                    .map(|e| {
                        Ok(lir::ValibotEntry {
                            key: e.key.clone(),
                            schema: self.valibot(&e.schema, name, source)?,
                        })
                    })
                    .collect::<Result<_, String>>()?,
            },
            ValibotSchema::Pipe { schema, actions } => {
                let schema = Box::new(self.valibot(schema, name, source)?);
                let mut lowered = Vec::new();
                for action in actions {
                    let ValibotAction::Transform { params, body } = action;
                    let params: Vec<&str> = params.iter().map(String::as_str).collect();
                    let function = self.function(
                        Spec {
                            name: format!("{name} v.transform()"),
                            source,
                            params: &params,
                            is_async: false,
                            this: None,
                            module: None,
                            url: false,
                            kinds: &[],
                            entity: None,
                        },
                        Body::Statements(body),
                    )?;
                    lowered.push(lir::ValibotAction::Transform {
                        function: self.add(function),
                    });
                }
                lir::ValibotSchema::Pipe {
                    schema,
                    actions: lowered,
                }
            }
        })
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
                            kinds: &[],
                            entity: None,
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
                        kinds: &method.param_kinds,
                        entity: None,
                    },
                    Body::Statements(&method.body),
                )?;
                self.functions[id as usize] = Some(function);
            }
            let constructor = if class.constructor().is_empty() {
                None
            } else {
                let function = self.function(
                    Spec {
                        name: format!("{}.constructor", class.name()),
                        source: class.source(),
                        params: &[],
                        is_async: false,
                        this: Some(&this),
                        module: None,
                        url: false,
                        kinds: &[],
                        entity: None,
                    },
                    Body::Statements(class.constructor()),
                )?;
                Some(self.add(function))
            };
            // As the native backend registers them: any method or handler of the
            // hook's name; the shutdown hooks only with `enableShutdownHooks()`, or on a
            // standalone application context, whose `app.close()` runs them.
            let shutdown =
                !program.bootstrap.shutdown_hooks.is_empty() || program.bootstrap.context;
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
            // A provider's methods can be called by name (`useClass`), and a
            // controller's when a package calls them (`@OnEvent()`); methods that take
            // an `ExecutionContext` or a `CallHandler` cannot.
            let dispatchable = match class {
                Class::Provider(_) => true,
                Class::Controller(_) => class.methods().iter().any(|m| !m.decorators.is_empty()),
            };
            let dispatch = dispatchable.then(|| {
                class
                    .methods()
                    .iter()
                    .filter(|m| !m.getter && m.param_kinds.iter().all(|k| *k == ParamKind::Value))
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
                constructor,
            });
        }
        Ok(out)
    }

    /// The entities: each one's constructor, getters and `@Transform()` functions, with
    /// the class-transformer metadata that applies to `instanceToPlain`.
    fn entities(&mut self) -> Result<Vec<lir::Entity>, String> {
        let program = self.program;
        let mut out = Vec::new();
        for (index, entity) in program.entities.iter().enumerate() {
            let index = index as u32;
            let params: Vec<&str> = entity.params.iter().map(String::as_str).collect();
            let constructor = self.function(
                Spec {
                    name: format!("new {}", entity.name),
                    source: &entity.source,
                    params: &params,
                    is_async: false,
                    this: None,
                    module: None,
                    url: false,
                    kinds: &[],
                    entity: Some(index),
                },
                Body::Constructor(entity),
            )?;
            let constructor = self.add(constructor);
            let mut getters = Vec::new();
            for getter in &entity.getters {
                let function = self.function(
                    Spec {
                        name: format!("{}.{}", entity.name, getter.name),
                        source: &entity.source,
                        params: &[],
                        is_async: false,
                        this: None,
                        module: None,
                        url: false,
                        kinds: &[],
                        entity: Some(index),
                    },
                    Body::Statements(&getter.body),
                )?;
                getters.push(lir::MethodRef {
                    name: getter.name.clone(),
                    function: self.add(function),
                });
            }
            // Only what applies to `instanceToPlain`, grouped by property in order.
            let mut transforms: Vec<lir::PropertyTransforms> = Vec::new();
            for t in &entity.transforms {
                if t.to_class_only && !t.to_plain_only {
                    continue;
                }
                let function = self.function(
                    Spec {
                        name: format!("{}.{} @Transform", entity.name, t.property),
                        source: &entity.source,
                        // Not names a body can refer to: the bindings are.
                        params: &["#value", "#key", "#obj"],
                        is_async: false,
                        this: None,
                        module: None,
                        url: false,
                        kinds: &[],
                        entity: Some(index),
                    },
                    Body::Transform(t),
                )?;
                let function = self.add(function);
                match transforms.iter_mut().find(|p| p.property == t.property) {
                    Some(list) => list.functions.push(function),
                    None => transforms.push(lir::PropertyTransforms {
                        property: t.property.clone(),
                        functions: vec![function],
                    }),
                }
            }
            let names = |rules: &[crate::ir::TransformerRule]| -> Vec<String> {
                rules
                    .iter()
                    .filter(|r| r.to_plain())
                    .map(|r| r.property.clone())
                    .collect()
            };
            out.push(lir::Entity {
                name: entity.name.clone(),
                source: lir_source(&entity.source),
                constructor,
                getters,
                exposed: names(&entity.exposed),
                excluded: names(&entity.excluded),
                transforms,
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
                kinds: &[],
                entity: None,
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
                    kinds: &[],
                    entity: None,
                },
                Body::Statements(&factory.body),
            )?;
            out.push(self.add(function));
        }
        Ok(out)
    }

    /// `factory(data, ctx)` of a decorator made with `createParamDecorator()`.
    fn param_factory(&mut self, factory: &crate::ir::ParamFactory) -> Result<lir::FuncId, String> {
        let params: Vec<&str> = factory.params.iter().map(String::as_str).collect();
        if params.len() != 2 {
            return Err(format!(
                "the factory of `{}` must have two parameters",
                factory.name
            ));
        }
        let function = self.function(
            Spec {
                name: factory.name.clone(),
                source: &factory.source,
                params: &params,
                is_async: false,
                this: None,
                module: None,
                url: false,
                kinds: &[ParamKind::Value, ParamKind::Context],
                entity: None,
            },
            Body::Statements(&factory.body),
        )?;
        Ok(self.add(function))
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

    /// The global enhancers of one kind: the `APP_*` providers in module order, then
    /// `app.useGlobal*()` in call order.
    fn global_enhancers(
        &self,
        kind: EnhancerKind,
        module_order: &[usize],
    ) -> Result<Vec<lir::Enhancer>, String> {
        let program = self.program;
        let mut out = Vec::new();
        for &m in module_order {
            for app in program.modules[m]
                .enhancers
                .iter()
                .filter(|e| e.kind == kind)
            {
                out.push(self.enhancer(kind, &app.enhancer, m, lir::Role::Enhancer)?);
            }
        }
        for global in program.bootstrap.globals.iter().filter(|g| g.kind == kind) {
            out.push(self.enhancer(kind, &global.enhancer, 0, lir::Role::Injectable)?);
        }
        Ok(out)
    }

    /// One guard, interceptor or pipe, for a route of `module` (or the `APP_*`
    /// provider of `module`).
    fn enhancer(
        &self,
        kind: EnhancerKind,
        enhancer: &Enhancer,
        module: usize,
        role: lir::Role,
    ) -> Result<lir::Enhancer, String> {
        let wiring = self.wiring;
        let (class, instance) = match enhancer {
            Enhancer::ParsePipe { pipe: p, options } => return pipe(*p, options),
            Enhancer::ValidationPipe { options } => {
                return Ok(lir::Enhancer::ValidationPipe {
                    options: lir::ValidationOptions {
                        transform: options.transform.unwrap_or(false),
                        disable_error_messages: options.disable_error_messages.unwrap_or(false),
                        whitelist: options.whitelist,
                        forbid_non_whitelisted: options.forbid_non_whitelisted,
                        forbid_unknown_values: options.forbid_unknown_values,
                        skip_missing_properties: options.skip_missing_properties,
                        stop_at_first_error: options.stop_at_first_error,
                        validate_custom_decorators: options
                            .validate_custom_decorators
                            .unwrap_or(false),
                    },
                    exception_factory: match &options.exception_factory {
                        Some(id) => Some(
                            *(self.helpers.get(id))
                                .ok_or_else(|| format!("unknown `exceptionFactory` `{id}`"))?,
                        ),
                        None => None,
                    },
                });
            }
            Enhancer::ClassSerializer => return Ok(lir::Enhancer::ClassSerializer),
            Enhancer::StandardSchemaPipe { options } => {
                let status = options.error_http_status_code.unwrap_or(400);
                let (status, error) = crate::nest::http_error_by_code(status).ok_or_else(|| {
                    format!("`errorHttpStatusCode` {status} is not a status of `HttpErrorByCode`")
                })?;
                return Ok(lir::Enhancer::StandardSchemaPipe {
                    options: lir::StandardSchemaPipeOptions {
                        transform: options.transform.unwrap_or(true),
                        validate_custom_decorators: options
                            .validate_custom_decorators
                            .unwrap_or(false),
                        status,
                        error: error.to_owned(),
                        max_error_messages_length: options.max_error_messages_length,
                    },
                });
            }
            // The route's `@SerializeOptions()` are filled in per route ([`Self::routes`]).
            Enhancer::StandardSchemaSerializer { schema } => {
                return Ok(lir::Enhancer::StandardSchemaSerializer {
                    default: *schema,
                    handler: None,
                    class: None,
                });
            }
            Enhancer::ParseFilePipe { options } => return parse_file_pipe(options),
            Enhancer::Package {
                specifier, name, ..
            } => {
                let class = wiring
                    .package_class(specifier, name)
                    .ok_or_else(|| format!("unknown enhancer class `{name}` of {specifier}"))?;
                let package = self
                    .packages
                    .iter()
                    .position(|p| p == specifier)
                    .ok_or_else(|| format!("{specifier} is not among the packages used"))?;
                return Ok(lir::Enhancer::Package {
                    package: package as u32,
                    name: name.clone(),
                    module: module as u32,
                    class: class as u32,
                    role,
                });
            }
            Enhancer::Instance { class } => {
                let address = enhancer as *const Enhancer as usize;
                let index = self
                    .instances
                    .iter()
                    .position(|(a, _)| *a == address)
                    .ok_or_else(|| format!("no instance of `{class}`"))?;
                (class, Some(index as u32))
            }
            Enhancer::Class { class } => (class, None),
        };
        let index = wiring
            .class_index(class)
            .ok_or_else(|| format!("unknown enhancer class `{class}`"))?;
        let method_name = match kind {
            EnhancerKind::Guard => "canActivate",
            EnhancerKind::Interceptor => "intercept",
            EnhancerKind::Pipe => "transform",
            EnhancerKind::Filter => "catch",
        };
        let method = wiring.classes[index]
            .methods()
            .iter()
            .find(|m| m.name == method_name)
            .ok_or_else(|| format!("`{class}` has no `{method_name}()` method"))?;
        // What the method's parameters get, as the native backend passes them.
        let args = (0..method.params.len())
            .map(|i| {
                match (
                    method
                        .param_kinds
                        .get(i)
                        .copied()
                        .unwrap_or(ParamKind::Value),
                    kind,
                    i,
                ) {
                    (ParamKind::Context, _, _) => lir::EnhancerArg::Context,
                    (ParamKind::CallHandler, _, _) => lir::EnhancerArg::Next,
                    (ParamKind::Value, EnhancerKind::Pipe | EnhancerKind::Filter, 0) => {
                        lir::EnhancerArg::Value
                    }
                    (ParamKind::Value, EnhancerKind::Pipe, 1) => lir::EnhancerArg::Metadata,
                    _ => lir::EnhancerArg::Undefined,
                }
            })
            .collect();
        let function = self.method(class, method_name);
        Ok(match instance {
            Some(instance) => lir::Enhancer::Instance {
                instance,
                method: function,
                args,
            },
            None => lir::Enhancer::Class {
                module: module as u32,
                class: index as u32,
                role,
                method: function,
                args,
            },
        })
    }

    /// `global`, then `own` for a route or a message handler of `module`.
    fn enhancers<'e>(
        &self,
        kind: EnhancerKind,
        global: &[lir::Enhancer],
        own: impl Iterator<Item = &'e Enhancer>,
        module: usize,
    ) -> Result<Vec<lir::Enhancer>, String> {
        let mut list = global.to_vec();
        for enhancer in own {
            list.push(self.enhancer(kind, enhancer, module, lir::Role::Injectable)?);
        }
        Ok(list)
    }

    /// The parameter at `index`. `factory` is that of a custom decorator.
    fn param(
        &self,
        index: usize,
        param: &crate::ir::Param,
        factory: Option<lir::FuncId>,
        pipes: Vec<lir::Enhancer>,
    ) -> Result<lir::Param, String> {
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
            // `req.ip`; Nest pipes no `@Ip()`.
            ParamDecorator::Ip => (lir::Extract::Ip, lir::ParamType::Custom),
            // `metadata.type` is `custom` for both (`ParamsTokenFactory`); no
            // pipe reads it.
            ParamDecorator::Req => (lir::Extract::Request, lir::ParamType::Custom),
            ParamDecorator::Res => (lir::Extract::Response, lir::ParamType::Custom),
            // `req[data || 'file']` (the frontend lets `data` be `file` only)
            // and `req.files`, with `metadata.type` `custom`.
            ParamDecorator::UploadedFile => (lir::Extract::File, lir::ParamType::Custom),
            ParamDecorator::UploadedFiles => (lir::Extract::Files, lir::ParamType::Custom),
            ParamDecorator::ConnectedSocket => (lir::Extract::Socket, lir::ParamType::Socket),
            ParamDecorator::MessageBody => (
                lir::Extract::Payload { name: key.clone() },
                lir::ParamType::Payload,
            ),
            ParamDecorator::Acknowledgement => (
                lir::Extract::Acknowledgement,
                lir::ParamType::Acknowledgement,
            ),
            ParamDecorator::Custom => (
                lir::Extract::Custom {
                    function: factory.ok_or("a custom parameter decorator without its factory")?,
                },
                lir::ParamType::Custom,
            ),
        };
        let metatype = self.metatype(&param.metatype)?;
        Ok(lir::Param {
            index: index as u32,
            extract,
            param_type,
            data: key,
            metatype,
            pipes,
            schema: param.schema,
        })
    }

    /// The factories of the custom decorators among `params`.
    fn param_factories<'p>(
        &mut self,
        params: impl Iterator<Item = Option<&'p crate::ir::Param>>,
    ) -> Result<Vec<Option<lir::FuncId>>, String> {
        params
            .map(|param| match param.and_then(|p| p.factory.as_ref()) {
                Some(factory) => self.param_factory(factory).map(Some),
                None => Ok(None),
            })
            .collect()
    }

    /// The gateways, as `SocketModule` finds them: every provider of every module.
    fn gateways(&mut self, module_order: &[usize]) -> Result<Vec<lir::Gateway>, String> {
        let (wiring, program) = (self.wiring, self.program);
        if program.providers.iter().all(|p| p.gateway.is_none()) {
            return Ok(Vec::new());
        }
        let guards = self.global_enhancers(EnhancerKind::Guard, module_order)?;
        let interceptors = self.global_enhancers(EnhancerKind::Interceptor, module_order)?;
        let pipes = self.global_enhancers(EnhancerKind::Pipe, module_order)?;
        let mut out = Vec::new();
        for &module in module_order {
            // A `Map` by token: the last provider of a token, where the first was.
            let mut providers: Vec<&di::ProviderDef> = Vec::new();
            for entry in &wiring.graph.modules[module].providers {
                let Entry::Defined(def) = entry else { continue };
                match providers.iter_mut().find(|p| p.token == def.token) {
                    Some(first) => *first = def,
                    None => providers.push(def),
                }
            }
            for def in providers {
                let di::Provide::Class(class) = def.provide else {
                    continue;
                };
                let Some(Class::Provider(provider)) = wiring.classes.get(class).copied() else {
                    continue;
                };
                let Some(gateway) = &provider.gateway else {
                    continue;
                };
                let lists = [guards.as_slice(), &interceptors, &pipes];
                out.push(self.gateway(provider, gateway, module, class, lists)?);
            }
        }
        Ok(out)
    }

    /// `global`: the guards, interceptors and pipes of the application.
    fn gateway(
        &mut self,
        provider: &crate::ir::Provider,
        gateway: &crate::ir::Gateway,
        module: usize,
        class: usize,
        global: [&[lir::Enhancer]; 3],
    ) -> Result<lir::Gateway, String> {
        let source = &provider.source;
        let mut value = |what: &str, value: &Expr| {
            self.value_function(format!("{} {what}", provider.name), source, value, None)
        };
        let port = gateway.port.as_ref().map(|port| value("port", port));
        let options = gateway
            .options
            .as_ref()
            .map(|options| value("options", options));
        let (port, options) = (port.transpose()?, options.transpose()?);
        let method = |name: &str| provider.methods.iter().any(|m| m.name == name);
        let hook = |name: &str| -> Result<Option<lir::GatewayHook>, String> {
            if !method(name) {
                return Ok(None);
            }
            let own = gateway.hook_filters.iter().filter(|h| h.method == name);
            let own = own.flat_map(|h| &h.filters);
            Ok(Some(lir::GatewayHook {
                function: self.method(&provider.id, name),
                filters: self.filters(gateway.filters.iter().chain(own), module)?,
            }))
        };
        let (handle_connection, handle_disconnect) =
            (hook("handleConnection")?, hook("handleDisconnect")?);
        let after_init = method("afterInit").then(|| self.method(&provider.id, "afterInit"));
        let set_server = gateway.set_server.as_ref();
        let set_server = set_server.map(|name| self.method(&provider.id, name));
        let mut handlers = Vec::new();
        for handler in &gateway.handlers {
            let factories = self.param_factories(handler.params.iter().map(Option::as_ref))?;
            // `Object.keys()` of the parameters' metadata: the last one first.
            let mut params = Vec::new();
            for (index, param) in handler.params.iter().enumerate().rev() {
                let Some(param) = param else { continue };
                let own = gateway.pipes.iter().chain(&handler.pipes);
                let own = own.chain(&param.pipes);
                let pipes = self.enhancers(EnhancerKind::Pipe, global[2], own, module)?;
                params.push(self.param(index, param, factories[index], pipes)?);
            }
            // `getArgumentsLength()`: up to the last one with a decorator.
            let arity = params.first().map_or(0, |param| param.index + 1);
            let guards = gateway.guards.iter().chain(&handler.guards);
            let interceptors = gateway.interceptors.iter().chain(&handler.interceptors);
            let filters = gateway.filters.iter().chain(&handler.filters);
            handlers.push(lir::MessageHandler {
                message: self.value_function(
                    format!("{}.{} message", provider.name, handler.method),
                    source,
                    &handler.message,
                    None,
                )?,
                handler: self.method(&provider.id, &handler.method),
                handler_name: handler.method.clone(),
                class_metadata: self.metadata(&gateway.metadata, source)?,
                handler_metadata: self.metadata(&handler.metadata, source)?,
                guards: self.enhancers(EnhancerKind::Guard, global[0], guards, module)?,
                interceptors: self.enhancers(
                    EnhancerKind::Interceptor,
                    global[1],
                    interceptors,
                    module,
                )?,
                params,
                arity,
                filters: self.filters(filters, module)?,
                acknowledges: handler.acknowledges,
            });
        }
        Ok(lir::Gateway {
            module: module as u32,
            class: class as u32,
            name: provider.name.clone(),
            port,
            options,
            set_server,
            after_init,
            handle_connection,
            handle_disconnect,
            handlers,
        })
    }

    fn filters<'e>(
        &self,
        filters: impl Iterator<Item = &'e Enhancer>,
        module: usize,
    ) -> Result<Vec<lir::Filter>, String> {
        filters
            .map(|filter| {
                let (Enhancer::Class { class } | Enhancer::Instance { class }) = filter else {
                    return Err("an exception filter that is no class".to_owned());
                };
                let provider = self.program.providers.iter().find(|p| &p.id == class);
                let catches = provider.and_then(|p| p.catches.clone());
                Ok(lir::Filter {
                    catches: catches.ok_or_else(|| format!("`{class}` has no `@Catch()`"))?,
                    filter: self.enhancer(
                        EnhancerKind::Filter,
                        filter,
                        module,
                        lir::Role::Injectable,
                    )?,
                })
            })
            .collect()
    }

    fn metatype(&self, metatype: &Metatype) -> Result<lir::Metatype, String> {
        Ok(match metatype {
            Metatype::Undefined => lir::Metatype::Undefined,
            Metatype::Global { name } => lir::Metatype::Global { name: name.clone() },
            Metatype::Class { id } => lir::Metatype::Dto {
                index: self
                    .program
                    .dtos
                    .iter()
                    .position(|d| &d.id == id)
                    .ok_or_else(|| format!("unknown DTO `{id}`"))? as u32,
            },
        })
    }

    fn routes(&mut self, module_order: &[usize]) -> Result<Vec<lir::Route>, String> {
        let (wiring, program) = (self.wiring, self.program);
        let mapped = mapped_routes(
            wiring,
            module_order,
            program.bootstrap.global_prefix.as_ref(),
        );
        if program.bootstrap.fastify.is_some() {
            self.diagnostics.extend(declared_twice(&mapped));
        }
        let global_guards = self.global_enhancers(EnhancerKind::Guard, module_order)?;
        let global_interceptors = self.global_enhancers(EnhancerKind::Interceptor, module_order)?;
        let global_pipes = self.global_enhancers(EnhancerKind::Pipe, module_order)?;
        let mut out = Vec::new();
        for route in mapped {
            let controller = route.controller;
            let r = route.route;
            // The factories of custom decorators, by parameter.
            let factories = self.param_factories(r.params.iter().map(Some))?;
            let guards = self.enhancers(
                EnhancerKind::Guard,
                &global_guards,
                controller.guards.iter().chain(&r.guards),
                route.module,
            )?;
            let mut interceptors = self.enhancers(
                EnhancerKind::Interceptor,
                &global_interceptors,
                controller.interceptors.iter().chain(&r.interceptors),
                route.module,
            )?;
            // What `StandardSchemaSerializerInterceptor` reads through the Reflector.
            for interceptor in &mut interceptors {
                if let lir::Enhancer::StandardSchemaSerializer { handler, class, .. } = interceptor
                {
                    *handler = r.serialize_schema;
                    *class = controller.serialize_schema;
                }
            }
            let mut params = Vec::new();
            // `Object.keys(ROUTE_ARGS_METADATA)`: the last parameter first.
            for (index, param) in r.params.iter().enumerate().rev() {
                // Global, controller and handler pipes, then the parameter's own;
                // none for `@Headers()`, `@Req()` and `@Res()`, which Nest does not pipe.
                let pipes = if matches!(
                    param.decorator,
                    ParamDecorator::Headers
                        | ParamDecorator::Ip
                        | ParamDecorator::Req
                        | ParamDecorator::Res
                ) {
                    Vec::new()
                } else {
                    self.enhancers(
                        EnhancerKind::Pipe,
                        &global_pipes,
                        controller.pipes.iter().chain(&r.pipes).chain(&param.pipes),
                        route.module,
                    )?
                };
                params.push(self.param(index, param, factories[index], pipes)?);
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
                guards,
                interceptors,
                params,
                arity: r.params.len() as u32,
                response: match r.response {
                    None if r.sse => lir::ResponseMode::Sse,
                    None => lir::ResponseMode::Nest,
                    Some(ResponseUse::Passthrough) => lir::ResponseMode::Passthrough,
                    Some(ResponseUse::Owned) => lir::ResponseMode::Owned,
                },
                render: r.render.clone(),
            });
        }
        Ok(out)
    }

    fn bootstrap(&mut self, modules: &[usize]) -> Result<lir::Bootstrap, String> {
        let b = &self.program.bootstrap;
        if b.logger == Some(lir::LoggerSetting::App) {
            return Err(
                "the `logger` option of `NestFactory.create()` cannot be an object of the application here"
                    .to_owned(),
            );
        }
        let mut providers = Vec::new();
        for get in &b.providers {
            match self.app_get(get, modules, b.context) {
                Ok(provider) => providers.push(provider),
                Err(found) => {
                    self.diagnostics.push(found);
                    providers.push(lir::BootstrapProvider::Class {
                        module: 0,
                        class: 0,
                    });
                }
            }
        }
        let port_value = match &b.port {
            PortExpr::Value { value } => Some(value),
            _ => None,
        };
        let computed = port_value.is_some() || b.host_value.is_some();
        let before_listen = if b.before_listen.is_empty() && !computed {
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
                    url: false,
                    kinds: &[],
                    entity: None,
                },
                Body::BeforeListen {
                    statements: &b.before_listen,
                    listen: computed.then_some((port_value, b.host_value.as_ref())),
                },
            )?;
            Some(self.add(function))
        };
        let failure_handler = if b.failure_handler.is_empty() {
            None
        } else {
            let function = self.function(
                Spec {
                    name: "bootstrap().catch()".to_owned(),
                    source: &b.source,
                    params: &[],
                    is_async: false,
                    this: None,
                    module: None,
                    url: false,
                    kinds: &[],
                    entity: None,
                },
                Body::BeforeListen {
                    statements: &b.failure_handler,
                    listen: None,
                },
            )?;
            Some(self.add(function))
        };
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
                    kinds: &[],
                    entity: None,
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
                PortExpr::Value { .. } => lir::Port::Value,
            },
            global_prefix: b.global_prefix.as_ref().and_then(|prefix| {
                // `normalizePrefix`: a leading slash, no trailing one; `''` mounts nothing.
                let normalized = normalize_prefix(&prefix.prefix);
                (!normalized.is_empty()).then(|| lir::GlobalPrefix {
                    written: (prefix.prefix != normalized).then(|| prefix.prefix.clone()),
                    prefix: normalized,
                    excluded: prefix.exclude.iter().map(|r| r.mount.clone()).collect(),
                })
            }),
            shutdown_signals: (!b.shutdown_hooks.is_empty())
                .then(|| shutdown_signals(&b.shutdown_hooks)),
            after_listen,
            layers: Vec::new(),
            host: b.host.clone(),
            cors: b.cors.clone(),
            start_failure: b.start_failure,
            before_listen,
            providers,
            logger: b.logger.clone(),
            buffer_logs: b.buffer_logs,
            failure_handler,
            entry: match &b.entry {
                Some(id) => Some(
                    *self
                        .helpers
                        .get(id)
                        .ok_or_else(|| format!("unknown entry function `{id}`"))?,
                ),
                None => None,
            },
            sites: b.sites.clone(),
            raw_body: b.raw_body,
            force_close_connections: b.force_close_connections,
            no_body_parser: b.body_parser == Some(false),
            no_abort_on_error: b.abort_on_error == Some(false),
            static_assets: b.static_assets.clone(),
            serve_files: b.serve_files,
            releases: b.releases,
            swagger: b.swagger.as_ref().map(|s| lir::swagger::Swagger {
                documents: s.documents.clone(),
                setups: s.setups.clone(),
                assets: s.assets.clone(),
                assets_size: s.assets_size,
            }),
            context: b.context,
            fastify: b.fastify,
            route_lines: if b.app_logger {
                crate::nest::route_lines(self.wiring, modules, b.global_prefix.as_ref())
                    .into_iter()
                    .map(|(context, message)| lir::NestLine { context, message })
                    .collect()
            } else {
                Vec::new()
            },
        })
    }

    /// What `app.get(token)` returns: as Nest's `InstanceLinksHost`, the last module (in
    /// the container's order) whose providers, injectables or controllers have the
    /// token, or with `{ strict: true }` the context's module only. A class provider
    /// (its methods are called by name) and, on a standalone application context
    /// (`context`), a `useValue` or `useFactory` provider of a string token, or no
    /// provider at all (Nest's `UnknownElementException` when the call runs).
    fn app_get(
        &self,
        get: &crate::ir::AppGet,
        modules: &[usize],
        context: bool,
    ) -> Result<lir::BootstrapProvider, Diagnostic> {
        let wiring = self.wiring;
        let located = |code: &'static str, message: String, help: Option<&str>| Diagnostic {
            code,
            message,
            help: help.map(str::to_owned),
            file: get.source.file.clone(),
            line: get.source.line,
            column: get.source.column,
        };
        const HELP: &str = "`app.get()` in `bootstrap()` is supported for a class provider of the application or of a supported package (`ConfigService`), whose methods the bootstrap then calls";
        let token = match &get.token {
            crate::ir::Token::Class { id, .. } => wiring.class_index(id).map(di::Token::Class),
            crate::ir::Token::Package { specifier, name } => {
                wiring.package_class(specifier, name).map(di::Token::Class)
            }
            crate::ir::Token::String { value } => Some(di::Token::Name(value.clone())),
            _ => {
                return Err(located(
                    BOOTSTRAP_CODE,
                    format!(
                        "`app.get({})` with this token is not supported yet",
                        get.name
                    ),
                    Some(HELP),
                ));
            }
        };
        let not_found = || {
            located(
                crate::wiring::WIRING_CODE,
                format!(
                    "Nest could not find {} element (this provider does not exist in the current context)",
                    get.name
                ),
                None,
            )
        };
        // Nest's name of the token in `UnknownElementException`: the class's name or the
        // string.
        let missing = || {
            Ok(lir::BootstrapProvider::Missing {
                name: match &get.token {
                    crate::ir::Token::Class { name, .. }
                    | crate::ir::Token::Package { name, .. } => name.clone(),
                    crate::ir::Token::String { value } => value.clone(),
                    _ => get.name.clone(),
                },
            })
        };
        if get.missing && context {
            return missing();
        }
        let token = match token {
            Some(token) => token,
            None if context => return missing(),
            None => return Err(not_found()),
        };
        let scope: Vec<usize> = match &get.strict_module {
            None => modules.to_vec(),
            Some(id) => {
                let index = wiring.program.modules.iter().position(|m| &m.id == id);
                modules
                    .iter()
                    .copied()
                    .filter(|&m| Some(m) == index)
                    .collect()
            }
        };
        // The last link of the token: `(module, what it is)`, `None` for a controller or
        // an enhancer.
        let mut last: Option<(usize, Option<&di::Provide>)> = None;
        for &m in &scope {
            let module = &wiring.graph.modules[m];
            for entry in &module.providers {
                if let Entry::Defined(def) = entry
                    && def.token == token
                {
                    last = Some((m, Some(&def.provide)));
                }
            }
            let classes = module
                .injectables
                .iter()
                .chain(module.controllers.iter().filter_map(|e| match e {
                    Entry::Defined(c) => Some(c),
                    Entry::Undefined => None,
                }));
            for &class in classes {
                if token == di::Token::Class(class) {
                    last = Some((m, None));
                }
            }
        }
        let string = matches!(get.token, crate::ir::Token::String { .. });
        match last {
            None if context => missing(),
            None => Err(not_found()),
            Some((module, Some(di::Provide::Class(class)))) if !string => {
                Ok(lir::BootstrapProvider::Class {
                    module: module as u32,
                    class: *class as u32,
                })
            }
            // A string token's value: the code reads it as any value.
            Some((module, Some(di::Provide::Value(value)))) if string && context => {
                Ok(lir::BootstrapProvider::Value {
                    module: module as u32,
                    value: *value as u32,
                })
            }
            Some((module, Some(di::Provide::Factory { factory, .. }))) if string && context => {
                Ok(lir::BootstrapProvider::Factory {
                    module: module as u32,
                    factory: *factory as u32,
                })
            }
            Some(_) if string && context => Err(located(
                BOOTSTRAP_CODE,
                format!(
                    "`app.get({})` returns an instance of a class, an alias or a controller here, which is not supported yet for a string token: the bootstrap code reads a string token's provider as a value (`useValue`, `useFactory`)",
                    get.name
                ),
                Some(HELP),
            )),
            Some(_) => Err(located(
                BOOTSTRAP_CODE,
                format!(
                    "`app.get({})` returns a value, an alias, a controller or an enhancer here, which is not supported yet",
                    get.name
                ),
                Some(HELP),
            )),
        }
    }

    /// Lowers one body.
    fn function(&mut self, spec: Spec<'_, 'a>, body: Body<'_>) -> Result<lir::Function, String> {
        let mut builder = Builder {
            lowering: self,
            source: spec.source,
            this: spec.this,
            entity: spec.entity,
            module: spec.module,
            is_async: spec.is_async,
            in_closure: false,
            locals: 0,
            scopes: vec![Vec::new()],
            closures: Vec::new(),
            url: None,
            breakables: Vec::new(),
        };
        for (i, param) in spec.params.iter().enumerate() {
            let slot = builder.slot();
            let binding = match spec.kinds.get(i) {
                Some(ParamKind::Context) => Binding::Context(slot),
                Some(ParamKind::CallHandler) => Binding::Next(slot),
                Some(ParamKind::Value) | None => Binding::Slot(slot),
            };
            builder.bind(param, binding);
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
            Body::Constructor(entity) => {
                // The fields, defined or assigned, then the body.
                for f in &entity.fields {
                    code.push(lir::Op::This);
                    builder.expr(&f.value, &mut code)?;
                    code.push(if entity.define_fields {
                        lir::Op::Define {
                            key: f.name.clone(),
                        }
                    } else {
                        lir::Op::Set {
                            key: f.name.clone(),
                        }
                    });
                }
                builder.statements(&entity.constructor, &mut code)?;
            }
            Body::Transform(transform) => {
                // `({ value: v, key, obj, type })`: copies of the arguments, and
                // `TransformationType.CLASS_TO_PLAIN`.
                for binding in &transform.bindings {
                    match binding.field.as_str() {
                        "value" => code.push(lir::Op::Load { slot: 0 }),
                        "key" => code.push(lir::Op::Load { slot: 1 }),
                        "obj" => code.push(lir::Op::Load { slot: 2 }),
                        "type" => code.push(lir::Op::Number { value: 1.0 }),
                        other => return Err(format!("unknown transform field `{other}`")),
                    }
                    let slot = builder.slot();
                    code.push(lir::Op::Store { slot });
                    builder.bind(&binding.name, Binding::Slot(slot));
                }
                builder.statements(&transform.body, &mut code)?;
            }
            Body::BeforeListen { statements, listen } => {
                builder.statements(statements, &mut code)?;
                if let Some((port, host)) = listen {
                    for value in [port, host] {
                        match value {
                            Some(value) => builder.expr(value, &mut code)?,
                            None => code.push(lir::Op::Undefined),
                        }
                    }
                    code.push(lir::Op::Array { count: 2 });
                    code.push(lir::Op::Return);
                }
            }
        }
        let (locals, closures) = (builder.locals, builder.closures);
        let param_kinds = if spec.kinds.iter().all(|k| *k == ParamKind::Value) {
            Vec::new()
        } else {
            spec.kinds
                .iter()
                .map(|kind| match kind {
                    ParamKind::Value => lir::ParamKind::Value,
                    ParamKind::Context => lir::ParamKind::Context,
                    ParamKind::CallHandler => lir::ParamKind::CallHandler,
                })
                .collect()
        };
        Ok(lir::Function {
            name: spec.name,
            source: lir_source(spec.source),
            params: spec.params.len() as u32 + u32::from(spec.url),
            param_kinds,
            locals,
            is_async: spec.is_async,
            class: spec.this.map(|t| t.index),
            entity: spec.entity,
            code,
            closures,
        })
    }
}

/// What a function is, besides its body.
struct Spec<'s, 'a> {
    /// What each parameter is (empty: all values).
    kinds: &'s [ParamKind],
    /// The entity whose instance is `this`.
    entity: Option<u32>,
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
    /// An entity's field initializers and constructor body.
    Constructor(&'b Entity),
    /// A `@Transform()` function: its bindings, then its body.
    Transform(&'b crate::ir::EntityTransform),
    /// The statements before `app.listen()`, then (`listen`) `return [port, host]` of
    /// the port and host computed there.
    BeforeListen {
        statements: &'b [Stmt],
        listen: Option<(Option<&'b Expr>, Option<&'b Expr>)>,
    },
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
    /// The `ExecutionContext` parameter in this slot.
    Context(u32),
    /// The `CallHandler` parameter in this slot.
    Next(u32),
}

/// Lowers the statements of one function.
struct Builder<'l, 'a> {
    lowering: &'l mut Lowering<'a>,
    source: &'l Source,
    this: Option<&'l ThisClass<'a>>,
    /// The entity whose instance is `this` ([`lir::Op::This`]).
    entity: Option<u32>,
    module: Option<usize>,
    is_async: bool,
    in_closure: bool,
    locals: u32,
    scopes: Vec<Vec<(String, Binding)>>,
    closures: Vec<lir::Closure>,
    /// The slot of `after_listen`'s URL.
    url: Option<u32>,
    /// The loops (`true`) and `switch` blocks around the code being lowered, innermost
    /// last ([`lir::Op::Break`]'s depth).
    breakables: Vec<bool>,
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
        let diagnostic = diagnostic(self.source, format!("{what} is not supported yet"));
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
                Stmt::Loop {
                    test,
                    body,
                    update,
                    post,
                } => {
                    self.breakables.push(true);
                    let result = self.lower_loop(test.as_ref(), body, update.as_ref(), *post);
                    self.breakables.pop();
                    code.push(result?);
                }
                Stmt::ForOf {
                    name,
                    iterable,
                    message,
                    body,
                } => {
                    // The array (an array is read live, as its iterator reads it) or the
                    // iterator (a `Map`'s, a `Set`'s) and the next index; each run asks
                    // again whether there is a next element.
                    self.expr(iterable, code)?;
                    let (array, index) = (self.slot(), self.slot());
                    code.extend([
                        Op::Iterable {
                            message: message.clone(),
                        },
                        Op::Store { slot: array },
                        Op::Number { value: 0.0 },
                        Op::Store { slot: index },
                    ]);
                    self.breakables.push(true);
                    self.scopes.push(Vec::new());
                    let element = self.slot();
                    self.bind(name, Binding::Slot(element));
                    let mut run = vec![
                        Op::Load { slot: array },
                        Op::Load { slot: index },
                        Op::HasNext,
                        Op::If {
                            then: Vec::new(),
                            otherwise: vec![Op::Break { depth: 0 }],
                        },
                        Op::Load { slot: array },
                        Op::Load { slot: index },
                        Op::Element,
                        Op::Store { slot: element },
                        Op::Load { slot: index },
                        Op::Update {
                            delta: 1.0,
                            prefix: false,
                        },
                        Op::Store { slot: index },
                        Op::Pop,
                    ];
                    let result = self.scoped(body, &mut run);
                    self.scopes.pop();
                    self.breakables.pop();
                    result?;
                    code.push(Op::Loop {
                        body: run,
                        next: Vec::new(),
                    });
                }
                Stmt::Switch {
                    discriminant,
                    cases,
                } => self.switch(discriminant, cases, code)?,
                Stmt::Break => {
                    if self.breakables.is_empty() {
                        return Err("`break` outside a loop or a `switch`".to_owned());
                    }
                    code.push(Op::Break { depth: 0 });
                }
                Stmt::Try {
                    body,
                    binding,
                    handler,
                    finalizer,
                } => {
                    let mut body_code = Vec::new();
                    self.scoped(body, &mut body_code)?;
                    let catch = match handler {
                        Some(handler) => {
                            self.scopes.push(Vec::new());
                            let slot = match binding {
                                Some(name) => {
                                    let slot = self.slot();
                                    self.bind(name, Binding::Slot(slot));
                                    Some(slot)
                                }
                                None => None,
                            };
                            let mut handler_code = Vec::new();
                            let result = self.statements(handler, &mut handler_code);
                            self.scopes.pop();
                            result?;
                            Some(lir::Catch {
                                slot,
                                body: handler_code,
                            })
                        }
                        None => None,
                    };
                    let finally = match finalizer {
                        Some(finalizer) => {
                            let mut finally_code = Vec::new();
                            self.scoped(finalizer, &mut finally_code)?;
                            Some(finally_code)
                        }
                        None => None,
                    };
                    code.push(Op::Try {
                        body: body_code,
                        catch,
                        finally,
                    });
                }
                Stmt::Rethrow { value } => {
                    self.expr(value, code)?;
                    code.push(Op::Throw);
                }
                Stmt::ThrowNew { class, message } => {
                    if let Some(message) = message {
                        self.expr(message, code)?;
                    }
                    code.push(Op::ThrowNew {
                        class: class.clone(),
                        message: message.is_some(),
                    });
                }
                Stmt::Continue => {
                    let depth = self
                        .breakables
                        .iter()
                        .rev()
                        .position(|is_loop| *is_loop)
                        .ok_or("`continue` outside a loop")?;
                    code.push(Op::Continue {
                        depth: depth as u32,
                    });
                }
            }
        }
        Ok(())
    }

    /// A loop: the test (`while`, `for`) at the start of each run of the body, or after
    /// it (`do...while`), then the update.
    fn lower_loop(
        &mut self,
        test: Option<&Expr>,
        body: &[Stmt],
        update: Option<&Expr>,
        post: bool,
    ) -> Result<lir::Op, String> {
        use lir::Op;
        let mut check = Vec::new();
        if let Some(test) = test {
            self.expr(test, &mut check)?;
            check.push(Op::If {
                then: Vec::new(),
                otherwise: vec![Op::Break { depth: 0 }],
            });
        }
        let mut run = Vec::new();
        let mut next = Vec::new();
        if post {
            self.scoped(body, &mut run)?;
            next.extend(check);
        } else {
            run.extend(check);
            self.scoped(body, &mut run)?;
        }
        if let Some(update) = update {
            self.expr(update, &mut next)?;
            next.push(Op::Pop);
        }
        Ok(Op::Loop { body: run, next })
    }

    /// `switch`: the discriminant once, the tests in source order until one is `===`
    /// to it (or the `default` clause's index), then every clause from that one on in a
    /// block that `break` leaves (fall through).
    fn switch(
        &mut self,
        discriminant: &Expr,
        cases: &[crate::ir::Case],
        code: &mut Vec<lir::Op>,
    ) -> Result<(), String> {
        use lir::Op;
        let none = cases.len() as f64;
        self.expr(discriminant, code)?;
        let (value, matched) = (self.slot(), self.slot());
        code.extend([
            Op::Store { slot: value },
            Op::Number { value: none },
            Op::Store { slot: matched },
        ]);
        let unmatched = [
            Op::Load { slot: matched },
            Op::Number { value: none },
            Op::Binary {
                operator: lir::BinaryOp::StrictEquals,
            },
        ];
        for (index, case) in cases.iter().enumerate() {
            let Some(test) = &case.test else { continue };
            let mut compare = vec![Op::Load { slot: value }];
            self.expr(test, &mut compare)?;
            compare.push(Op::Binary {
                operator: lir::BinaryOp::StrictEquals,
            });
            code.extend(unmatched.clone());
            code.extend([
                Op::And { right: compare },
                Op::If {
                    then: vec![
                        Op::Number {
                            value: index as f64,
                        },
                        Op::Store { slot: matched },
                    ],
                    otherwise: Vec::new(),
                },
            ]);
        }
        if let Some(default) = cases.iter().position(|case| case.test.is_none()) {
            code.extend(unmatched.clone());
            code.push(Op::If {
                then: vec![
                    Op::Number {
                        value: default as f64,
                    },
                    Op::Store { slot: matched },
                ],
                otherwise: Vec::new(),
            });
        }
        // The clauses share one scope, as in JavaScript.
        self.breakables.push(false);
        self.scopes.push(Vec::new());
        let mut body = Vec::new();
        let mut result = Ok(());
        for (index, case) in cases.iter().enumerate() {
            let mut run = Vec::new();
            result = self.statements(&case.body, &mut run);
            if result.is_err() {
                break;
            }
            body.extend([
                Op::Load { slot: matched },
                Op::Number {
                    value: index as f64,
                },
                Op::Binary {
                    operator: lir::BinaryOp::LessOrEqual,
                },
                Op::If {
                    then: run,
                    otherwise: Vec::new(),
                },
            ]);
        }
        self.scopes.pop();
        self.breakables.pop();
        result?;
        code.push(Op::Block { body });
        Ok(())
    }

    /// An arrow function: its parameters are new slots of the function.
    fn closure(&mut self, params: &[String], body: &[Stmt]) -> Result<u32, String> {
        self.closure_of(params, body, false)
    }

    /// An arrow function, `async` or not. The code of an async one may `await`.
    fn closure_of(
        &mut self,
        params: &[String],
        body: &[Stmt],
        is_async: bool,
    ) -> Result<u32, String> {
        self.scopes.push(Vec::new());
        let slots: Vec<u32> = params
            .iter()
            .map(|name| {
                let slot = self.slot();
                self.bind(name, Binding::Slot(slot));
                slot
            })
            .collect();
        let was_in_closure = std::mem::replace(&mut self.in_closure, !is_async);
        let now_async = is_async || self.is_async;
        let was_async = std::mem::replace(&mut self.is_async, now_async);
        let breakables = std::mem::take(&mut self.breakables);
        let mut code = Vec::new();
        let result = self.statements(body, &mut code);
        self.in_closure = was_in_closure;
        self.is_async = was_async;
        self.breakables = breakables;
        self.scopes.pop();
        result?;
        self.closures.push(lir::Closure {
            params: slots,
            code,
            is_async,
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
                Some(Binding::Context(_) | Binding::Next(_)) => {
                    return Err(format!(
                        "`{name}` is an `ExecutionContext` or a `CallHandler` used as a value"
                    ));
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
            Expr::Index { object, index } => {
                self.expr(object, code)?;
                self.expr(index, code)?;
                code.push(Op::GetIndex);
            }
            Expr::CheckedMember {
                object,
                property,
                prototypes,
            } => {
                self.expr(object, code)?;
                code.push(Op::GetChecked {
                    key: property.clone(),
                    prototypes: prototypes.iter().map(|p| lir_prototype(*p)).collect(),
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
            Expr::Builtin {
                id,
                this,
                args,
                callee,
                prototypes,
                callbacks,
            } => {
                if let Some(this) = this {
                    self.expr(this, code)?;
                    // V8 reads the method off the receiver before the arguments run:
                    // `null` and `undefined` throw there.
                    let method = id.rsplit('.').next().unwrap_or(id);
                    code.push(Op::MethodOf {
                        method: method.to_owned(),
                    });
                }
                self.exprs(args, code)?;
                let mut closures = Vec::with_capacity(callbacks.len());
                for callback in callbacks {
                    let Expr::Arrow { params, body } = callback else {
                        return Err(format!("`{callee}` takes arrow functions only"));
                    };
                    closures.push(self.closure(params, body)?);
                }
                code.push(Op::Builtin {
                    builtin: id.clone(),
                    this: this.is_some(),
                    argc: args.len() as u32,
                    callee: callee.clone(),
                    prototypes: prototypes.iter().map(|p| lir_prototype(*p)).collect(),
                    closures,
                });
            }
            Expr::Package { function, args } => {
                self.exprs(args, code)?;
                code.push(Op::Package {
                    function: function.clone(),
                    argc: args.len() as u32,
                });
            }
            Expr::Scope { id } => {
                let index = self.scope_index(id)?;
                code.push(Op::LoadScope { index });
            }
            Expr::Boot { call, args } => {
                if args.len() != call.arity() {
                    return Err(format!("`{call:?}` with {} values", args.len()));
                }
                self.exprs(args, code)?;
                code.push(Op::Boot { call: call.clone() });
            }
            Expr::FunctionCall { function, args } => {
                let id = *self
                    .lowering
                    .helpers
                    .get(function)
                    .ok_or_else(|| format!("unknown function `{function}`"))?;
                self.exprs(args, code)?;
                code.push(Op::CallFunction {
                    function: id,
                    argc: args.len() as u32,
                });
            }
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
            Expr::Function {
                params,
                body,
                is_async,
            } => {
                let closure = self.closure_of(params, body, *is_async)?;
                code.push(Op::Function { closure });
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
                    Target::Scope { id } => {
                        let index = self.scope_index(id)?;
                        code.extend([Op::LoadScope { index }, update, Op::StoreScope { index }]);
                    }
                    Target::Index { object, index } => {
                        self.expr(object, code)?;
                        let (o, i, new) = (self.slot(), self.slot(), self.slot());
                        code.push(Op::Store { slot: o });
                        self.expr(index, code)?;
                        code.extend([
                            Op::Store { slot: i },
                            Op::Load { slot: o },
                            Op::Load { slot: i },
                            Op::GetIndex,
                            update,
                            Op::Store { slot: new },
                            Op::Load { slot: o },
                            Op::Load { slot: i },
                            Op::Load { slot: new },
                            Op::SetIndex,
                        ]);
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
            Expr::ContextRequest { context } => {
                let param = self.context(context)?;
                code.push(Op::ContextRequest { param });
            }
            Expr::ContextStatus { context } => {
                let param = self.context(context)?;
                code.push(Op::ContextStatus { param });
            }
            Expr::ContextMessage { context, part } => {
                let param = self.context(context)?;
                code.push(Op::ContextMessage { param, part: *part });
            }
            Expr::BaseWsFilter { exception, context } => {
                self.expr(exception, code)?;
                let param = self.context(context)?;
                code.push(Op::BaseWsFilter { param });
            }
            Expr::ContextName { context, target } => {
                let param = self.context(context)?;
                code.push(Op::ContextName {
                    param,
                    target: reflect_target(*target),
                });
            }
            Expr::Reflect {
                method,
                key,
                context,
                targets,
            } => {
                let param = self.context(context)?;
                code.push(Op::Reflect {
                    param,
                    method: match method {
                        ReflectMethod::Get => lir::ReflectMethod::Get,
                        ReflectMethod::GetAllAndOverride => lir::ReflectMethod::GetAllAndOverride,
                        ReflectMethod::GetAllAndMerge => lir::ReflectMethod::GetAllAndMerge,
                    },
                    key: meta_key(key),
                    targets: targets.iter().map(|t| reflect_target(*t)).collect(),
                });
            }
            Expr::RequestQuery { object } => {
                self.expr(object, code)?;
                code.push(Op::RequestQuery);
            }
            Expr::RequestPath { object } => {
                self.expr(object, code)?;
                code.push(Op::RequestPath);
            }
            Expr::ResponseCall { object, call, args } => {
                if args.len() != call.arity() {
                    return Err(format!("a response call with {} arguments", args.len()));
                }
                self.expr(object, code)?;
                for arg in args {
                    self.expr(arg, code)?;
                }
                code.push(Op::Response { call: call.clone() });
            }
            Expr::Handle { next } => match self.lookup(next) {
                Some(Binding::Next(param)) => code.push(Op::Handle { param }),
                _ => return Err(format!("`{next}` is not a `CallHandler` parameter")),
            },
            Expr::RxPipe {
                source,
                callee,
                operators,
            } => {
                self.expr(source, code)?;
                let mut lowered = Vec::new();
                for operator in operators {
                    let kind = match operator.kind {
                        RxOperatorKind::Map => lir::RxOperatorKind::Map,
                        RxOperatorKind::Tap => lir::RxOperatorKind::Tap,
                        RxOperatorKind::Filter => lir::RxOperatorKind::Filter,
                        RxOperatorKind::Take => lir::RxOperatorKind::Take,
                    };
                    if kind == lir::RxOperatorKind::Take {
                        let Some(count) = &operator.count else {
                            return Err("`take()` without a count".to_owned());
                        };
                        self.expr(count, code)?;
                        lowered.push(lir::RxOperator {
                            kind,
                            closure: None,
                        });
                        continue;
                    }
                    let Some(Expr::Arrow { params, body }) = &operator.callback else {
                        return Err("an RxJS operator takes an arrow function".to_owned());
                    };
                    if params.len() > 2 {
                        return Err("an operator callback takes at most two parameters".to_owned());
                    }
                    lowered.push(lir::RxOperator {
                        kind,
                        closure: Some(self.closure(params, body)?),
                    });
                }
                code.push(Op::RxPipe {
                    callee: callee.clone(),
                    operators: lowered,
                });
            }
            Expr::RxSource { source, args } => {
                self.exprs(args, code)?;
                code.push(Op::RxSource {
                    source: match source {
                        RxSourceKind::Interval => lir::RxSourceKind::Interval,
                        RxSourceKind::Timer => lir::RxSourceKind::Timer,
                        RxSourceKind::Of => lir::RxSourceKind::Of,
                        RxSourceKind::From => lir::RxSourceKind::From,
                        RxSourceKind::Empty => lir::RxSourceKind::Empty,
                    },
                    argc: args.len() as u32,
                });
            }
            Expr::New { class, args } => {
                let entity = self
                    .lowering
                    .program
                    .entities
                    .iter()
                    .position(|e| &e.id == class)
                    .ok_or_else(|| format!("`new {class}()` of no entity"))?;
                self.exprs(args, code)?;
                code.push(Op::New {
                    entity: entity as u32,
                    argc: args.len() as u32,
                });
            }
            Expr::This => {
                if self.entity.is_none() {
                    return Err("`this` outside an entity's code".to_owned());
                }
                code.push(Op::This);
            }
            Expr::Log {
                level,
                logger,
                timestamp,
                args,
            } => {
                if let Some(context) = logger {
                    self.expr(context, code)?;
                }
                self.exprs(args, code)?;
                code.push(Op::CallGlobal {
                    function: lir::GlobalFunction::Log {
                        level: *level,
                        instance: logger.is_some(),
                        timestamp: *timestamp,
                    },
                    argc: args.len() as u32 + u32::from(logger.is_some()),
                });
            }
            Expr::UseLogger { setting, context } => {
                if matches!(
                    setting,
                    lir::LoggerSetting::Logger | lir::LoggerSetting::App
                ) {
                    match context {
                        Some(context) => self.expr(context, code)?,
                        None => code.push(Op::Undefined),
                    }
                }
                code.push(Op::UseLogger {
                    setting: setting.clone(),
                });
            }
            Expr::FlushLogs => code.push(Op::FlushLogs),
            Expr::Optional { value, name, then } => {
                self.expr(value, code)?;
                let slot = self.slot();
                code.extend([Op::Store { slot }, Op::Load { slot }, Op::IsNullish]);
                self.scopes.push(vec![(name.clone(), Binding::Slot(slot))]);
                let mut rest = Vec::new();
                let result = self.expr(then, &mut rest);
                self.scopes.pop();
                result?;
                code.push(Op::If {
                    then: vec![Op::Undefined],
                    otherwise: rest,
                });
            }
            Expr::IsNullish { value } => {
                self.expr(value, code)?;
                code.push(Op::IsNullish);
            }
            Expr::TypeOf { value } => {
                self.expr(value, code)?;
                code.push(Op::TypeOf);
            }
            Expr::InstanceOf { value, target } => {
                self.expr(value, code)?;
                match target {
                    InstanceTarget::Named { names } => code.push(Op::InstanceOf {
                        class: lir::InstanceClass::Named {
                            names: names.clone(),
                        },
                    }),
                    InstanceTarget::Array => code.push(Op::InstanceOf {
                        class: lir::InstanceClass::Array,
                    }),
                    InstanceTarget::Exception { name } => code.push(Op::InstanceOf {
                        class: lir::InstanceClass::Error { name: name.clone() },
                    }),
                    InstanceTarget::Builtin { name } => code.push(Op::InstanceOf {
                        class: lir::InstanceClass::Builtin { name: name.clone() },
                    }),
                }
            }
            Expr::Iterable { value, message } => {
                self.expr(value, code)?;
                code.push(Op::Iterable {
                    message: message.clone(),
                });
            }
            Expr::Element { array, index } => {
                self.expr(array, code)?;
                code.extend([
                    Op::Number {
                        value: f64::from(*index),
                    },
                    Op::Element,
                ]);
            }
            Expr::RestFrom { array, start } => {
                self.expr(array, code)?;
                code.push(Op::RestFrom { start: *start });
            }
            Expr::ObjectRest { value, excluded } => {
                self.expr(value, code)?;
                code.push(Op::ObjectRest {
                    excluded: excluded.clone(),
                });
            }
            Expr::Caught { read, value } => {
                self.expr(value, code)?;
                code.push(Op::Caught {
                    read: match read {
                        CaughtRead::Status => lir::CaughtRead::Status,
                        CaughtRead::Response => lir::CaughtRead::Response,
                        CaughtRead::Message => lir::CaughtRead::Message,
                        CaughtRead::Name => lir::CaughtRead::Name,
                        CaughtRead::String => lir::CaughtRead::String,
                        CaughtRead::Stack => lir::CaughtRead::Stack,
                    },
                });
            }
            Expr::Coercible {
                value,
                property,
                text,
            } => {
                self.expr(value, code)?;
                code.push(Op::Coercible {
                    property: property.clone(),
                    text: text.clone(),
                });
            }
            Expr::SpreadArray { items } => {
                // Each spread is copied when it is reached, as JavaScript iterates it
                // then.
                for item in items {
                    match item {
                        ArrayItem::Item { value } => {
                            self.expr(value, code)?;
                            code.push(Op::Array { count: 1 });
                        }
                        ArrayItem::Spread { value, message } => {
                            self.expr(value, code)?;
                            code.extend([
                                Op::Iterable {
                                    message: message.clone(),
                                },
                                Op::RestFrom { start: 0 },
                            ]);
                        }
                    }
                }
                code.push(Op::Concat {
                    count: items.len() as u32,
                });
            }
        }
        Ok(())
    }

    /// The index of module-level value `id` ([`lir::Program::scope`]).
    fn scope_index(&self, id: &str) -> Result<u32, String> {
        self.lowering
            .scope
            .get(id)
            .copied()
            .ok_or_else(|| format!("unknown module-level value `{id}`"))
    }

    /// The slot of the `ExecutionContext` parameter `name`.
    fn context(&self, name: &str) -> Result<u32, String> {
        match self.lookup(name) {
            Some(Binding::Context(slot)) => Ok(slot),
            _ => Err(format!("`{name}` is not an `ExecutionContext` parameter")),
        }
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
            Target::Scope { id } => {
                let index = self.scope_index(id)?;
                if combine.is_some() {
                    code.push(Op::LoadScope { index });
                }
                self.expr(value, code)?;
                if let Some(operator) = combine {
                    code.push(Op::Binary { operator });
                }
                code.extend([Op::Dup, Op::StoreScope { index }]);
            }
            Target::Index { object, index } => {
                self.expr(object, code)?;
                let (o, i, v) = (self.slot(), self.slot(), self.slot());
                code.push(Op::Store { slot: o });
                self.expr(index, code)?;
                code.push(Op::Store { slot: i });
                if combine.is_some() {
                    code.extend([Op::Load { slot: o }, Op::Load { slot: i }, Op::GetIndex]);
                }
                self.expr(value, code)?;
                if let Some(operator) = combine {
                    code.push(Op::Binary { operator });
                }
                code.extend([
                    Op::Store { slot: v },
                    Op::Load { slot: o },
                    Op::Load { slot: i },
                    Op::Load { slot: v },
                    Op::SetIndex,
                    Op::Load { slot: v },
                ]);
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
            Global::ProcessEnv => {
                let [name] = args else {
                    return Err("`process.env` is read with one name".to_owned());
                };
                self.expr(name, code)?;
                code.push(call(G::ProcessEnv, 1));
            }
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
        if let Receiver::Provider { index } = receiver {
            // `app.get(X).method(...)`: by name, whatever class the provider is.
            let name = self
                .lowering
                .program
                .bootstrap
                .providers
                .get(*index as usize)
                .map_or("provider", |get| get.name.as_str());
            self.exprs(args, code)?;
            code.push(Op::CallProvider {
                provider: *index,
                method: method.to_owned(),
                callee: format!("{name}.{method}"),
                argc: args.len() as u32,
            });
            return Ok(());
        }
        if let Receiver::Local { name } = receiver {
            // `config.get(...)` in a factory: by name on the instance `inject` gave it.
            if let Some(class) = class {
                let declared = self
                    .lowering
                    .wiring
                    .classes
                    .iter()
                    .find(|c| c.id() == class)
                    .and_then(|c| c.methods().iter().find(|m| m.name == method));
                if declared.is_some_and(|m| {
                    m.getter || m.param_kinds.iter().any(|k| *k != ParamKind::Value)
                }) {
                    self.unsupported(
                        "a method that takes an `ExecutionContext` or a `CallHandler`",
                    );
                }
            }
            self.expr(&Expr::Local { name: name.clone() }, code)?;
            self.exprs(args, code)?;
            code.push(Op::CallValue {
                method: method.to_owned(),
                callee: format!("{name}.{method}"),
                argc: args.len() as u32,
            });
            return Ok(());
        }
        if let Receiver::Value { object, callee } = receiver {
            self.expr(object, code)?;
            self.exprs(args, code)?;
            code.push(Op::CallValue {
                method: method.to_owned(),
                callee: format!("{callee}.{method}"),
                argc: args.len() as u32,
            });
            return Ok(());
        }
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
            Receiver::Provider { .. } | Receiver::Local { .. } | Receiver::Value { .. } => {
                unreachable!("called by name above")
            }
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

/// `ParseFilePipe`, with its options.
fn parse_file_pipe(options: &crate::ir::ParseFileOptions) -> Result<lir::Enhancer, String> {
    let status = options.error_http_status_code.unwrap_or(400);
    let (status, error) = crate::nest::http_error_by_code(status).ok_or_else(|| {
        format!("`errorHttpStatusCode` {status} is not a status of `HttpErrorByCode`")
    })?;
    Ok(lir::Enhancer::ParseFilePipe {
        options: lir::ParseFileOptions {
            status,
            error: error.to_owned(),
            file_is_required: options.file_is_required.unwrap_or(true),
            validators: options
                .validators
                .iter()
                .map(|v| match v {
                    crate::ir::FileValidator::MaxSize {
                        max_size,
                        message,
                        error_message,
                    } => lir::FileValidator::MaxSize {
                        max_size: *max_size,
                        message: message.clone(),
                        error_message: error_message.clone(),
                    },
                    crate::ir::FileValidator::FileType {
                        file_type,
                        regexp,
                        error_message,
                        skip_magic_numbers_validation,
                        fallback_to_mimetype,
                        override_mime_type,
                    } => lir::FileValidator::FileType {
                        file_type: file_type.clone(),
                        regexp: *regexp,
                        error_message: error_message.clone(),
                        skip_magic_numbers_validation: *skip_magic_numbers_validation,
                        fallback_to_mimetype: *fallback_to_mimetype,
                        override_mime_type: *override_mime_type,
                    },
                })
                .collect(),
            from_12_7_0: options.from1270,
        },
    })
}

/// One of Nest's parse pipes, with its options.
fn pipe(pipe: Pipe, options: &crate::ir::ParseOptions) -> Result<lir::Enhancer, String> {
    let status = options.error_http_status_code.unwrap_or(400);
    let (status, error) = crate::nest::http_error_by_code(status).ok_or_else(|| {
        format!("`errorHttpStatusCode` {status} is not a status of `HttpErrorByCode`")
    })?;
    Ok(lir::Enhancer::ParsePipe {
        pipe: match pipe {
            Pipe::ParseIntPipe => lir::ParsePipe::Int,
            Pipe::ParseFloatPipe => lir::ParsePipe::Float,
            Pipe::ParseBoolPipe => lir::ParsePipe::Bool,
            Pipe::ParseUuidPipe => lir::ParsePipe::Uuid,
        },
        options: lir::ParseOptions {
            status,
            error: error.to_owned(),
            optional: options.optional.unwrap_or(false),
            version: options.version.clone(),
        },
    })
}

fn reflect_target(target: ReflectTarget) -> lir::ReflectTarget {
    match target {
        ReflectTarget::Handler => lir::ReflectTarget::Handler,
        ReflectTarget::Class => lir::ReflectTarget::Class,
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

fn lir_prototype(prototype: crate::ir::Prototype) -> lir::Prototype {
    match prototype {
        crate::ir::Prototype::String => lir::Prototype::String,
        crate::ir::Prototype::Array => lir::Prototype::Array,
        crate::ir::Prototype::Number => lir::Prototype::Number,
        crate::ir::Prototype::Boolean => lir::Prototype::Boolean,
        crate::ir::Prototype::Promise => lir::Prototype::Promise,
        crate::ir::Prototype::Object => lir::Prototype::Object,
    }
}
