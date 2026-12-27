//! Dependency injection wiring: the IR's modules and classes as the runtime's
//! [`di::Graph`], so that the build and the binary resolve them with the same code, and
//! Nest's startup errors as build diagnostics.

use nest_ultrafast_runtime::di::{
    self, Arg, ClassDef, Dep, Entry, Export, Graph, List, Make, ModuleDef, Provide, ProviderDef,
    Token as DiToken, WiringError,
};

use crate::{
    ir::{self, DepKind, Enhancer, ModuleEntry, Program, ProviderEntry, Source, Token, Usage},
    packages::{self, ModuleShape, PackageClass, PackageToken, Provided},
};

/// The diagnostic code of wiring that Nest rejects at startup (docs/diagnostics.md).
pub const WIRING_CODE: &str = "NU0009";

/// A located build error, rendered by the CLI like the frontend's diagnostics.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    pub code: &'static str,
    pub message: String,
    pub help: Option<String>,
    pub file: String,
    pub line: u32,
    pub column: u32,
}

/// A provider or controller of the IR.
#[derive(Clone, Copy)]
pub enum Class<'a> {
    Provider(&'a ir::Provider),
    Controller(&'a ir::Controller),
}

impl<'a> Class<'a> {
    pub fn id(&self) -> &'a str {
        match self {
            Class::Provider(p) => &p.id,
            Class::Controller(c) => &c.id,
        }
    }

    pub fn name(&self) -> &'a str {
        match self {
            Class::Provider(p) => &p.name,
            Class::Controller(c) => &c.name,
        }
    }

    pub fn source(&self) -> &'a Source {
        match self {
            Class::Provider(p) => &p.source,
            Class::Controller(c) => &c.source,
        }
    }

    pub fn deps(&self) -> &'a [ir::Dep] {
        match self {
            Class::Provider(p) => &p.deps,
            Class::Controller(c) => &c.deps,
        }
    }

    pub fn fields(&self) -> &'a [ir::Field] {
        match self {
            Class::Provider(p) => &p.fields,
            Class::Controller(c) => &c.fields,
        }
    }

    pub fn methods(&self) -> &'a [ir::Method] {
        match self {
            Class::Provider(p) => &p.methods,
            Class::Controller(c) => &c.methods,
        }
    }

    /// The constructor's body (empty: none).
    pub fn constructor(&self) -> &'a [ir::Stmt] {
        match self {
            Class::Provider(p) => &p.constructor,
            Class::Controller(c) => &c.constructor,
        }
    }
}

/// How a class holds one of its dependencies, from what the plan gives it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    /// Always an instance of the class its type names: `Arc<T>`, called statically.
    Static,
    /// An instance of some class (`useClass`), or `undefined` (`@Optional()`): its
    /// methods are called by name.
    Dynamic,
    /// A JavaScript value (`useValue`, `useFactory`): a field.
    Value,
    /// A provider of Nest's core module (`Reflector`).
    Builtin,
}

/// The program's classes (providers, then controllers) and its [`Graph`]: class `i` of
/// the graph is `classes[i]`, module `i` is `program.modules[i]`.
pub struct Wiring<'a> {
    pub program: &'a Program,
    pub classes: Vec<Class<'a>>,
    pub graph: Graph,
    /// The `useValue` providers, by [`di::Provide::Value`] index: `(module, entry)`.
    pub values: Vec<(usize, usize)>,
    /// The `useFactory` providers, by [`di::Provide::Factory`] index: `(module, entry)`.
    pub factories: Vec<(usize, usize)>,
    /// The classes of the packages the program uses, after the program's own:
    /// `graph.classes[classes.len() + i]` is `package_classes[i]` of package `.0`.
    pub package_classes: Vec<(&'static str, PackageClass)>,
}

impl<'a> Wiring<'a> {
    pub fn new(program: &'a Program) -> Result<Self, String> {
        let classes: Vec<Class<'a>> = program
            .providers
            .iter()
            .map(Class::Provider)
            .chain(program.controllers.iter().map(Class::Controller))
            .collect();
        let class_index = |id: &str| classes.iter().position(|c| c.id() == id);
        let module_index = |id: &str| program.modules.iter().position(|m| m.id == id);
        let unknown = |id: &str| format!("the IR refers to an unknown class `{id}`");

        // The packages' classes: the whole package's, then each module call's own.
        let mut package_classes: Vec<(&'static str, PackageClass)> = Vec::new();
        for package in packages::used(program) {
            for class in package.classes() {
                package_classes.push((package.specifier(), class));
            }
            for class in package.program_classes(program)? {
                package_classes.push((package.specifier(), class));
            }
        }
        let mut shapes: Vec<Option<ModuleShape>> = Vec::new();
        for module in &program.modules {
            shapes.push(match &module.package {
                None => None,
                Some(call) => {
                    let package = packages::support(call)?;
                    let shape = package.module(call, &module.id)?;
                    for class in &shape.classes {
                        package_classes.push((package.specifier(), class.clone()));
                    }
                    Some(shape)
                }
            });
        }
        let package_index = |specifier: &str, key: &str| {
            package_classes
                .iter()
                .position(|(s, class)| *s == specifier && class.key == key)
                .map(|i| classes.len() + i)
                .ok_or_else(|| format!("{specifier} has no class `{key}`"))
        };
        let package_token = |specifier: &str, token: &PackageToken| -> Result<DiToken, String> {
            Ok(match token {
                PackageToken::Class(key) => DiToken::Class(package_index(specifier, key)?),
                PackageToken::Name(name) => DiToken::Name(name.clone()),
                PackageToken::Builtin(name) => DiToken::Builtin(name.clone()),
            })
        };

        let mut graph = Graph {
            classes: classes
                .iter()
                .map(|c| ClassDef::new(c.name(), vec![]))
                .collect(),
            modules: Vec::new(),
            symbols: Vec::new(),
        };
        for (specifier, class) in &package_classes {
            let mut deps = Vec::new();
            for dep in &class.deps {
                let mut def = Dep::new(package_token(specifier, &dep.token)?);
                def.optional = dep.optional;
                deps.push(def);
            }
            graph.classes.push(ClassDef::new(&class.name, deps));
        }
        let first_extra = graph.classes.len();
        // A class that the program names but that no module lists (a dependency that
        // nobody provides, an export that nobody declares, a token class) gets a class
        // of its own. No module provides it, so the container reports it by name, as
        // Nest does.
        let mut extra: Vec<String> = Vec::new();
        let mut symbols: Vec<String> = Vec::new();
        let mut token = |graph: &mut Graph, token: &Token| -> Result<DiToken, String> {
            Ok(match token {
                Token::Class { id, name } => DiToken::Class(class_index(id).unwrap_or_else(|| {
                    let at = extra.iter().position(|e| e == id).unwrap_or_else(|| {
                        graph.classes.push(ClassDef::new(name, vec![]));
                        extra.push(id.to_owned());
                        extra.len() - 1
                    });
                    first_extra + at
                })),
                Token::Undefined => DiToken::Undefined,
                Token::Global { name } => DiToken::Global(name.clone()),
                Token::Builtin { name } => DiToken::Builtin(name.clone()),
                Token::String { value } => DiToken::Name(value.clone()),
                Token::Symbol { id, description } => {
                    DiToken::Symbol(symbols.iter().position(|s| s == id).unwrap_or_else(|| {
                        graph.symbols.push(description.clone());
                        symbols.push(id.clone());
                        symbols.len() - 1
                    }))
                }
                Token::Package { specifier, name } => {
                    DiToken::Class(package_index(specifier, name)?)
                }
            })
        };
        for (index, class) in classes.iter().enumerate() {
            let mut deps = Vec::new();
            for dep in class.deps() {
                let mut def = Dep::new(token(&mut graph, &dep.token)?);
                def.optional = dep.optional;
                if dep.kind == DepKind::Property {
                    def.key = Some(dep.name.clone());
                }
                deps.push(def);
            }
            graph.classes[index].deps = deps;
        }
        let mut values = Vec::new();
        let mut factories = Vec::new();
        for (m, module) in program.modules.iter().enumerate() {
            let entries = |list: &[ModuleEntry], find: &dyn Fn(&str) -> Option<usize>| {
                list.iter()
                    .map(|entry| match &entry.class {
                        None => Ok(Entry::Undefined),
                        Some(id) => find(id).map(Entry::Defined).ok_or_else(|| unknown(id)),
                    })
                    .collect::<Result<Vec<_>, String>>()
            };
            let mut providers = Vec::new();
            for (e, entry) in module.providers.iter().enumerate() {
                providers.push(match entry {
                    ProviderEntry::Class { class: None, .. } => Entry::Undefined,
                    ProviderEntry::Class {
                        class: Some(id), ..
                    } => Entry::Defined(ProviderDef::class(
                        class_index(id).ok_or_else(|| unknown(id))?,
                    )),
                    ProviderEntry::UseClass {
                        token: t, class, ..
                    } => Entry::Defined(ProviderDef::new(
                        token(&mut graph, t)?,
                        Provide::Class(class_index(class).ok_or_else(|| unknown(class))?),
                    )),
                    ProviderEntry::UseValue { token: t, .. } => {
                        values.push((m, e));
                        Entry::Defined(ProviderDef::new(
                            token(&mut graph, t)?,
                            Provide::Value(values.len() - 1),
                        ))
                    }
                    ProviderEntry::UseFactory {
                        token: t, inject, ..
                    } => {
                        factories.push((m, e));
                        let mut deps = Vec::new();
                        for i in inject {
                            let mut dep = Dep::new(token(&mut graph, &i.token)?);
                            dep.optional = i.optional;
                            deps.push(dep);
                        }
                        Entry::Defined(ProviderDef::new(
                            token(&mut graph, t)?,
                            Provide::Factory {
                                factory: factories.len() - 1,
                                inject: deps,
                            },
                        ))
                    }
                    ProviderEntry::UseExisting {
                        token: t, existing, ..
                    } => Entry::Defined(ProviderDef::new(
                        token(&mut graph, t)?,
                        Provide::Existing(token(&mut graph, existing)?),
                    )),
                });
            }
            let mut exports = Vec::new();
            for entry in &module.exports {
                exports.push(match &entry.token {
                    Token::Undefined => Entry::Undefined,
                    // A module class: any module of that class (Nest compares classes).
                    Token::Class { id, .. }
                        if program.modules.iter().any(|other| &other.metatype == id) =>
                    {
                        Entry::Defined(Export::Module(
                            program
                                .modules
                                .iter()
                                .position(|other| &other.metatype == id)
                                .expect("found above"),
                        ))
                    }
                    t => Entry::Defined(Export::Token(token(&mut graph, t)?)),
                });
            }
            let mut global = module.global;
            if let (Some(shape), Some(call)) = (&shapes[m], &module.package) {
                // What a package's module provides and exports.
                global |= shape.global;
                for (provided_token, provided) in &shape.providers {
                    let provide = match provided {
                        Provided::Class(key) => {
                            Provide::Class(package_index(&call.specifier, key)?)
                        }
                        Provided::Existing(existing) => {
                            Provide::Existing(package_token(&call.specifier, existing)?)
                        }
                    };
                    providers.push(Entry::Defined(ProviderDef::new(
                        package_token(&call.specifier, provided_token)?,
                        provide,
                    )));
                }
                for exported in &shape.exports {
                    exports.push(Entry::Defined(Export::Token(package_token(
                        &call.specifier,
                        exported,
                    )?)));
                }
            }
            let find = |enhancer: &Enhancer| match enhancer {
                Enhancer::Class { class } => class_index(class).ok_or_else(|| unknown(class)),
                Enhancer::Package {
                    specifier, name, ..
                } => package_index(specifier, name),
                _ => Err("not an enhancer class".to_owned()),
            };
            let mut enhancers = Vec::new();
            for enhancer in &module.enhancers {
                if is_class(&enhancer.enhancer) {
                    enhancers.push(find(&enhancer.enhancer)?);
                }
            }
            let mut injectables: Vec<usize> = Vec::new();
            for enhancer in injectable_classes(program, module) {
                let class = find(enhancer)?;
                if !injectables.contains(&class) {
                    injectables.push(class);
                }
            }
            let def = ModuleDef::new(&module.name)
                .metatype(&module.metatype)
                .global(global)
                .imports(entries(&module.imports, &module_index)?)
                .dynamic_imports(module.dynamic_imports)
                .providers(providers)
                .controllers(entries(&module.controllers, &class_index)?)
                .exports(exports)
                .injectables(injectables)
                .enhancers(enhancers);
            graph.modules.push(def);
        }
        Ok(Wiring {
            program,
            classes,
            graph,
            values,
            factories,
            package_classes,
        })
    }

    /// The graph index of package `specifier`'s class `key`.
    pub fn package_class(&self, specifier: &str, key: &str) -> Option<usize> {
        self.package_classes
            .iter()
            .position(|(s, class)| *s == specifier && class.key == key)
            .map(|i| self.classes.len() + i)
    }

    /// The graph index of a class of the application, by IR id.
    pub fn class_index(&self, id: &str) -> Option<usize> {
        self.classes.iter().position(|c| c.id() == id)
    }

    /// Where an error points: the import, entry, export or dependency.
    fn location(&self, error: &WiringError) -> &'a Source {
        let modules = &self.program.modules;
        match error {
            WiringError::UndefinedModule { module, index, .. } => {
                &modules[*module].imports[*index].source
            }
            WiringError::UndefinedEntry {
                module,
                list,
                index,
            } => match list {
                List::Providers => modules[*module].providers[*index].source(),
                List::Controllers => &modules[*module].controllers[*index].source,
                List::Exports => &modules[*module].exports[*index].source,
            },
            WiringError::UnknownExport { module, index } => {
                &modules[*module].exports[*index].source
            }
            WiringError::UnknownDependency { site, module }
            | WiringError::UndefinedDependency { site, module } => match site {
                di::Site::Class { class, dep } if *class < self.classes.len() => {
                    &self.classes[*class].deps()[*dep].source
                }
                // A package's class: where its module is imported or declared.
                di::Site::Class { .. } => &modules[*module].source,
                di::Site::Provider { module, entry, dep } => {
                    match &modules[*module].providers[*entry] {
                        ProviderEntry::UseFactory { inject, .. } => &inject[*dep].source,
                        other => other.source(),
                    }
                }
            },
            WiringError::Circular { token } => match token {
                DiToken::Class(class) if *class < self.classes.len() => {
                    self.classes[*class].source()
                }
                _ => &modules[0].source,
            },
        }
    }

    /// Nest's startup errors for this wiring, as located diagnostics: the first
    /// paragraph of Nest's message is the message, the rest the help.
    pub fn diagnostics(&self, errors: &[WiringError]) -> Vec<Diagnostic> {
        errors
            .iter()
            .map(|error| {
                let text = error.message(&self.graph);
                let text = text.trim_end();
                let (message, help) = match text.split_once("\n\n") {
                    Some((message, help)) => (message.to_owned(), Some(help.to_owned())),
                    None => (text.to_owned(), None),
                };
                let source = self.location(error);
                Diagnostic {
                    code: WIRING_CODE,
                    message,
                    help,
                    file: source.file.clone(),
                    line: source.line,
                    column: source.column,
                }
            })
            .collect()
    }

    /// Resolves the graph: the plan, or the diagnostics for what Nest would reject.
    pub fn plan(&self) -> Result<di::Plan, Vec<Diagnostic>> {
        self.graph
            .plan()
            .map_err(|errors| self.diagnostics(&errors))
    }

    /// How each class holds each of its dependencies (`shapes[class][dep]`), or the
    /// dependencies whose provider gives something the class's code cannot use: an
    /// instance where it reads a value, a value where it calls methods, an instance
    /// passed to a factory.
    pub fn shapes(&self, plan: &di::Plan) -> Result<Vec<Vec<Shape>>, Vec<Diagnostic>> {
        // What a planned instance is: the class of an instance, or `None` for a value.
        let made = |arg: &Arg| match arg {
            Arg::Instance(i) => Some(plan.instances[*i].class()),
            Arg::Undefined | Arg::Builtin => None,
        };
        let mut diagnostics = Vec::new();
        let unsupported = |source: &Source, message: String| Diagnostic {
            code: CUSTOM_PROVIDER_CODE,
            message,
            help: Some(SHAPE_HELP.to_owned()),
            file: source.file.clone(),
            line: source.line,
            column: source.column,
        };
        let mut shapes = Vec::new();
        for (c, class) in self.classes.iter().enumerate() {
            let mut own = Vec::new();
            for (d, dep) in class.deps().iter().enumerate() {
                let got: Vec<Option<Option<usize>>> = plan
                    .instances
                    .iter()
                    .filter(|p| p.make == Make::Class(c))
                    .map(|p| made(&p.args[d]))
                    .collect();
                let instance_of = got.iter().flatten().flatten().next().copied();
                let value = got.iter().flatten().any(Option::is_none);
                let token = self.graph.token_name(&self.graph.classes[c].deps[d].token);
                let shape = match (&dep.token, &dep.usage) {
                    (Token::Builtin { .. }, _) => Shape::Builtin,
                    (_, Usage::Value) => {
                        if let Some(other) = instance_of {
                            diagnostics.push(unsupported(
                                &dep.source,
                                format!(
                                    "`{}` is used as a value here (its type is not a class of the application), but `{token}` is provided by an instance of `{}`: injecting class instances as values is not supported yet",
                                    dep.name, self.graph.classes[other].name
                                ),
                            ));
                        }
                        Shape::Value
                    }
                    (_, Usage::Object { class: target }) => {
                        if value {
                            diagnostics.push(unsupported(
                                &dep.source,
                                format!(
                                    "`{}` is an object whose methods are called here, but `{token}` is provided by a value (`useValue` or `useFactory`): calling methods of injected values is not supported yet",
                                    dep.name
                                ),
                            ));
                        }
                        // Static when every instance gets an instance of the very class
                        // the type names (a class that is never created is dynamic).
                        let is_target = |other: &usize| {
                            self.classes
                                .get(*other)
                                .is_some_and(|k| Some(k.id()) == target.as_deref())
                        };
                        let all_static = !got.is_empty()
                            && got
                                .iter()
                                .all(|g| matches!(g, Some(Some(other)) if is_target(other)));
                        if all_static {
                            Shape::Static
                        } else {
                            Shape::Dynamic
                        }
                    }
                };
                own.push(shape);
            }
            shapes.push(own);
        }
        for planned in &plan.instances {
            let Make::Factory(f) = planned.make else {
                continue;
            };
            let (m, e) = self.factories[f];
            let ProviderEntry::UseFactory {
                inject, factory, ..
            } = &self.program.modules[m].providers[e]
            else {
                continue;
            };
            // What `inject` gives each parameter the factory reads, against what the
            // parameter's declared type says the code does with it.
            for (i, arg) in planned.args.iter().enumerate() {
                let Some(param) = factory.params.get(i) else {
                    break;
                };
                let object = factory.objects.get(i).copied().unwrap_or(false);
                let message = match made(arg) {
                    Some(Some(other)) if !object => Some(format!(
                        "`{param}` is used as a value here (its type is not a class), but this factory gets an instance of `{}`: type the parameter with its class (`{param}: {}`) to call its methods; reading class instances as values is not supported yet",
                        self.graph.classes[other].name, self.graph.classes[other].name
                    )),
                    Some(None) | None if object => Some(format!(
                        "`{param}` is an object whose methods are called here, but this factory gets a value (`useValue`, `useFactory`, or nothing for an optional token): calling methods of injected values is not supported yet"
                    )),
                    _ => None,
                };
                if let Some(message) = message {
                    diagnostics.push(unsupported(&inject[i].source, message));
                }
            }
        }
        if diagnostics.is_empty() {
            Ok(shapes)
        } else {
            diagnostics.dedup();
            Err(diagnostics)
        }
    }
}

/// The diagnostic code of providers nest-ultrafast cannot translate (docs/diagnostics.md).
pub const CUSTOM_PROVIDER_CODE: &str = "NU0005";

const SHAPE_HELP: &str = "nest-ultrafast holds an injected instance of a class as that class, and anything else as a JavaScript value; the dependency's declared type says which one the code expects";

/// A guard, interceptor or pipe that Nest creates with its dependencies: a class of
/// the application or of a package.
fn is_class(enhancer: &Enhancer) -> bool {
    matches!(enhancer, Enhancer::Class { .. } | Enhancer::Package { .. })
}

/// The classes Nest instantiates as injectables of `module`: the guards, interceptors
/// and pipes that its controllers name by class, as `DependenciesScanner`
/// collects them (per controller: guards, interceptors, pipes, each of the class and
/// then of its methods; then the parameters' pipes). Duplicates are left to the caller.
pub fn injectable_classes<'a>(program: &'a Program, module: &'a ir::Module) -> Vec<&'a Enhancer> {
    let mut ids = Vec::new();
    let mut push = |list: &'a [Enhancer]| {
        for enhancer in list {
            if is_class(enhancer) {
                ids.push(enhancer);
            }
        }
    };
    // The scanner reads the providers first; only gateways name enhancers there.
    for entry in &module.providers {
        let gateway = entry
            .class_id()
            .and_then(|id| program.providers.iter().find(|p| p.id == id))
            .and_then(|provider| provider.gateway.as_ref());
        for enhancer in gateway.iter().flat_map(|gateway| gateway.enhancers()) {
            push(std::slice::from_ref(enhancer));
        }
    }
    for entry in &module.controllers {
        let Some(controller) = entry
            .class
            .as_ref()
            .and_then(|id| program.controllers.iter().find(|c| &c.id == id))
        else {
            continue;
        };
        push(&controller.guards);
        controller.routes.iter().for_each(|r| push(&r.guards));
        push(&controller.interceptors);
        controller.routes.iter().for_each(|r| push(&r.interceptors));
        push(&controller.pipes);
        controller.routes.iter().for_each(|r| push(&r.pipes));
        for route in &controller.routes {
            for param in &route.params {
                push(&param.pipes);
            }
        }
    }
    ids
}

/// The wiring diagnostics of a program: Nest's startup errors (`NU0009`), then
/// providers whose kind the class's code cannot use (`NU0005`). Empty when Nest would
/// start it and nest-ultrafast can build it.
pub fn check(program: &Program) -> Result<Vec<Diagnostic>, String> {
    let packages = crate::packages::check(program);
    if !packages.is_empty() {
        return Ok(packages);
    }
    let wiring = Wiring::new(program)?;
    Ok(match wiring.plan() {
        Err(diagnostics) => diagnostics,
        Ok(plan) => wiring.shapes(&plan).err().unwrap_or_default(),
    })
}
