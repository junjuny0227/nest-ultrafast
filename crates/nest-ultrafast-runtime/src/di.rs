//! Nest's dependency injection container, at run time.
//!
//! A translated application describes its modules and classes as a [`Graph`]: what the
//! `@Module()` metadata and the constructors' `design:paramtypes` say, nothing more. The
//! container then does what `NestFactory.create()` does with them:
//!
//! 1. **Scan** ([`Graph::plan`]): the modules reachable from the root, in Nest's container
//!    order (depth first, imports in array order, each module once), with Nest's errors
//!    for an `undefined` import or entry and for an export the module does not have.
//! 2. **Resolve**: every provider and controller of every module gets its constructor
//!    arguments by token, with Nest's visibility rules (`Injector.lookupComponent`): the
//!    module's own providers first, then the providers that its imports export, depth
//!    first, through modules that the imports re-export. Providers are singletons per
//!    module that declares them; a class listed in two modules has two instances.
//! 3. **Instantiate** ([`Container::start`]): dependencies first, then the lifecycle
//!    hooks `onModuleInit` and `onApplicationBootstrap` in Nest's order: modules by
//!    distance from the root (deepest first), and inside a module by hierarchy level
//!    (classes without dependencies first), controllers before providers.
//!
//! The same [`Graph::plan`] runs in `nest-ultrafast build`, so wiring that Nest would
//! reject at startup fails the build, with Nest's own message ([`WiringError::message`]).
//! The generated code only adds what Rust needs to build each class (a [`Factory`]);
//! everything about tokens, modules and order is decided here, where dynamic modules,
//! other scopes and `ModuleRef` can be added later.

use std::{any::Any, collections::HashMap, sync::Arc};

use crate::{
    exception::Thrown,
    js::{self, Shared, Value},
    realm,
};

/// An instance of a provider or controller class.
pub type Instance = Arc<dyn Any + Send + Sync>;

/// An entry of a `@Module()` array: a class, or `undefined` because the class was not
/// initialized yet when the decorator ran (a circular import between files).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Entry<T> {
    Defined(T),
    Undefined,
}

/// An entry of `exports`: a provider token (a class index) or a module (a module index).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Export {
    Provider(usize),
    Module(usize),
}

/// A constructor parameter's token, as `design:paramtypes` holds it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Dep {
    /// A class of the application (a class index).
    Class(usize),
    /// `undefined`: the class was not initialized yet when the decorator ran.
    Undefined,
    /// A global constructor TypeScript writes for a type that is not a class: `Object`
    /// for an interface, `String` for `string`, ... No provider has these tokens here.
    Global(String),
    /// A provider that Nest's own global core module exports to every module, such as
    /// `Reflector`. It always resolves; the generated code supplies it.
    Builtin(String),
}

/// What an instance is to its module.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Role {
    /// An entry of `providers`.
    Provider,
    /// An entry of `controllers`.
    Controller,
    /// A guard, interceptor or pipe class that the module's controllers name in
    /// `@UseGuards()`, `@UseInterceptors()`, `@UsePipes()` or a parameter decorator:
    /// Nest keeps one instance per module in `module.injectables`.
    Injectable,
    /// `{ provide: APP_GUARD | APP_INTERCEPTOR | APP_PIPE, useClass }` in `providers`:
    /// a provider under a token of its own that no one can inject.
    Enhancer,
}

/// A provider or controller class.
#[derive(Clone, Debug)]
pub struct ClassDef {
    pub name: String,
    pub deps: Vec<Dep>,
}

impl ClassDef {
    pub fn new(name: &str, deps: Vec<Dep>) -> Self {
        ClassDef {
            name: name.to_owned(),
            deps,
        }
    }
}

/// A `@Module()` class and its metadata arrays, in source order.
#[derive(Clone, Debug, Default)]
pub struct ModuleDef {
    pub name: String,
    pub imports: Vec<Entry<usize>>,
    pub providers: Vec<Entry<usize>>,
    pub controllers: Vec<Entry<usize>>,
    pub exports: Vec<Entry<Export>>,
    /// Classes used as guards, interceptors and pipes by the module's controllers.
    pub injectables: Vec<usize>,
    /// The classes of `APP_*` providers, in `providers` order.
    pub enhancers: Vec<usize>,
}

impl ModuleDef {
    pub fn new(name: &str) -> Self {
        ModuleDef {
            name: name.to_owned(),
            ..ModuleDef::default()
        }
    }

    pub fn imports(mut self, entries: Vec<Entry<usize>>) -> Self {
        self.imports = entries;
        self
    }

    pub fn providers(mut self, entries: Vec<Entry<usize>>) -> Self {
        self.providers = entries;
        self
    }

    pub fn controllers(mut self, entries: Vec<Entry<usize>>) -> Self {
        self.controllers = entries;
        self
    }

    pub fn exports(mut self, entries: Vec<Entry<Export>>) -> Self {
        self.exports = entries;
        self
    }

    pub fn injectables(mut self, classes: Vec<usize>) -> Self {
        self.injectables = classes;
        self
    }

    pub fn enhancers(mut self, classes: Vec<usize>) -> Self {
        self.enhancers = classes;
        self
    }

    fn defined<T: Copy>(entries: &[Entry<T>]) -> impl Iterator<Item = T> + '_ {
        entries.iter().filter_map(|entry| match entry {
            Entry::Defined(item) => Some(*item),
            Entry::Undefined => None,
        })
    }

    /// `module.imports`, `module.providers`, `module.controllers`: Nest keeps them in a
    /// `Set` or `Map`, so a repeated entry counts once, at its first position.
    fn unique(entries: &[Entry<usize>]) -> Vec<usize> {
        let mut unique = Vec::new();
        for item in ModuleDef::defined(entries) {
            if !unique.contains(&item) {
                unique.push(item);
            }
        }
        unique
    }

    fn provides(&self, class: usize) -> bool {
        self.providers.contains(&Entry::Defined(class))
    }

    fn exports_item(&self, export: Export) -> bool {
        self.exports.contains(&Entry::Defined(export))
    }
}

/// What the application declares. `modules[0]` is the root module.
#[derive(Clone, Debug, Default)]
pub struct Graph {
    pub classes: Vec<ClassDef>,
    pub modules: Vec<ModuleDef>,
}

/// Which metadata array an `undefined` entry is in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum List {
    Providers,
    Controllers,
    Exports,
}

impl List {
    fn key(self) -> &'static str {
        match self {
            List::Providers => "providers",
            List::Controllers => "controllers",
            List::Exports => "exports",
        }
    }
}

/// Wiring that Nest rejects while it creates the application. Each variant is one of
/// Nest's exceptions; [`WiringError::message`] is its message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WiringError {
    /// `UndefinedModuleException`: `imports[index]` of `module` is `undefined`. `scope`
    /// is the chain of modules that imported `module`, from the root.
    UndefinedModule {
        module: usize,
        index: usize,
        scope: Vec<usize>,
    },
    /// `UndefinedModuleEntryException`: `providers`, `controllers` or `exports` has an
    /// `undefined` entry.
    UndefinedEntry {
        module: usize,
        list: List,
        index: usize,
    },
    /// `UnknownExportException`: `exports[index]` is neither a provider nor an import of
    /// `module`.
    UnknownExport { module: usize, index: usize },
    /// `UnknownDependenciesException`: constructor parameter `index` of `class` (in
    /// `module`) has no provider that `module` can see, or is the class itself.
    UnknownDependency {
        module: usize,
        class: usize,
        index: usize,
    },
    /// `UndefinedDependencyException`: constructor parameter `index` of `class` is
    /// `undefined`.
    UndefinedDependency {
        module: usize,
        class: usize,
        index: usize,
    },
    /// `CircularDependencyException`. Class tokens cannot form a cycle in a program that
    /// loads (one side is always `undefined` first), so this only guards the container.
    Circular { class: usize },
}

const COMMON_ERRORS: &str =
    "For more common dependency resolution issues, see: https://docs.nestjs.com/faq/common-errors";
const CIRCULAR_READ_MORE: &str = "https://docs.nestjs.com/fundamentals/circular-dependency";

impl WiringError {
    /// The message of the exception Nest 12 throws, verbatim (`@nestjs/core/errors/messages.js`).
    pub fn message(&self, graph: &Graph) -> String {
        let module_name = |m: usize| graph.modules[m].name.as_str();
        let class_name = |c: usize| graph.classes[c].name.as_str();
        match self {
            WiringError::UndefinedModule {
                module,
                index,
                scope,
            } => {
                let parent = module_name(*module);
                let scope: Vec<&str> = scope.iter().map(|&m| module_name(m)).collect();
                format!(
                    "Nest cannot create the {parent} instance.\n\
                     The module at index [{index}] of the {parent} \"imports\" array is undefined.\n\
                     \n\
                     Potential causes:\n\
                     - A circular dependency between modules. Use forwardRef() to avoid it. Read more: {CIRCULAR_READ_MORE}\n\
                     - The module at index [{index}] is of type \"undefined\". Check your import statements and the type of the module.\n\
                     \n\
                     Scope [{}]",
                    scope.join(" -> ")
                )
            }
            WiringError::UndefinedEntry {
                module,
                list,
                index,
            } => {
                let parent = module_name(*module);
                let key = list.key();
                let entry = &key[..key.len() - 1];
                format!(
                    "Nest cannot create the {parent} instance.\n\
                     The {entry} at index [{index}] of the {parent} \"{key}\" array is undefined.\n\
                     \n\
                     Potential causes:\n\
                     - A circular import between files, often through a barrel file (index.ts). Read more: {CIRCULAR_READ_MORE}\n\
                     - The {entry} at index [{index}] is of type \"undefined\". Check your import statements and the type of the {entry}."
                )
            }
            WiringError::UnknownExport { module, index } => {
                let token = match graph.modules[*module].exports[*index] {
                    Entry::Defined(Export::Provider(class)) => class_name(class),
                    Entry::Defined(Export::Module(module)) => module_name(module),
                    Entry::Undefined => "item",
                };
                let module = module_name(*module);
                format!(
                    "Nest cannot export a provider/module that is not a part of the currently processed module ({module}). \
                     Please verify whether the exported {token} is available in this particular context.\n\
                     \n\
                     Possible Solutions:\n\
                     - Is {token} part of the relevant providers/imports within {module}?\n\
                     \n\
                     {COMMON_ERRORS}\n"
                )
            }
            WiringError::UnknownDependency {
                module,
                class,
                index,
            }
            | WiringError::UndefinedDependency {
                module,
                class,
                index,
            } => unknown_dependencies(
                graph,
                *class,
                *index,
                module_name(*module),
                matches!(self, WiringError::UndefinedDependency { .. }),
            ),
            WiringError::Circular { class } => format!(
                "A circular dependency has been detected inside \"{}\". Please, make sure that each side of a \
                 bidirectional relationships are decorated with \"forwardRef()\". Note that circular relationships \
                 between custom providers (e.g., factories) are not supported since functions cannot be called more \
                 than once.",
                class_name(*class)
            ),
        }
    }
}

/// `UNKNOWN_DEPENDENCIES_MESSAGE(type, { index, name, dependencies }, moduleRef)`.
/// `undefined_context` is `UndefinedDependencyException`, whose context has no `name`.
fn unknown_dependencies(
    graph: &Graph,
    class: usize,
    index: usize,
    module_name: &str,
    undefined_context: bool,
) -> String {
    let deps = &graph.classes[class].deps;
    // `getDependencyName(dependency, '+', false)` for each, `?` for the missing one.
    let mut names: Vec<&str> = deps
        .iter()
        .map(|dep| match dep {
            Dep::Class(c) => graph.classes[*c].name.as_str(),
            Dep::Global(name) | Dep::Builtin(name) => name.as_str(),
            Dep::Undefined => "+",
        })
        .collect();
    names[index] = "?";
    let import_type_issue = matches!(&deps[index], Dep::Undefined)
        || matches!(&deps[index], Dep::Global(name) if name == "Object");
    // `getDependencyName(name, 'dependency')`
    let dependency = match (&deps[index], undefined_context) {
        (_, true) | (Dep::Undefined, _) => "dependency",
        (Dep::Class(c), false) => graph.classes[*c].name.as_str(),
        (Dep::Global(name) | Dep::Builtin(name), false) => name.as_str(),
    };
    let token = if !import_type_issue && !undefined_context {
        format!(" {dependency}")
    } else {
        String::new()
    };
    let context = if import_type_issue {
        "current"
    } else {
        module_name
    };
    let solutions = if import_type_issue {
        format!(
            "Potential solutions:\n\
             - The dependency at index [{index}] appears to be undefined at runtime\n\
             - This commonly occurs when using 'import type' instead of 'import' for injectable classes\n\
             - Check your imports and change:\n  \
             \u{274c} import type {{ SomeService }} from './some.service';\n  \
             \u{2705} import {{ SomeService }} from './some.service';\n\
             - Ensure the imported class is decorated with @Injectable() or is a valid provider\n\
             - If using dynamic imports, ensure the class is available at runtime, not just for type checking\n\
             \n\
             {COMMON_ERRORS}"
        )
    } else {
        format!(
            "Potential solutions:\n\
             - Is {module_name} a valid NestJS module?\n\
             - If {dependency} is a provider, is it part of the current {module_name}?\n\
             - If {dependency} is exported from a separate @Module, is that module imported within {module_name}?\n  \
             @Module({{\n    \
             imports: [ /* the Module containing {dependency} */ ]\n  \
             }})\n\
             \n\
             {COMMON_ERRORS}"
        )
    };
    format!(
        "Nest can't resolve dependencies of the {} ({}). Please make sure that the argument{token} at index \
         [{index}] is available in the {context} module.\n\n{solutions}",
        graph.classes[class].name,
        names.join(", ")
    )
}

/// One instance to create: the class, the module that declares it, and the instances
/// (indices into [`Plan::instances`]) its constructor takes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Planned {
    pub module: usize,
    pub class: usize,
    pub role: Role,
    /// The instances of the constructor's class dependencies, in parameter order
    /// ([`Dep::Builtin`] ones are not instances of the graph).
    pub deps: Vec<usize>,
}

/// The result of resolving a [`Graph`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    /// Modules in Nest's container order. Routes are registered in this order.
    pub modules: Vec<usize>,
    /// Every instance, each after its dependencies.
    pub instances: Vec<Planned>,
    /// Instances in the order Nest calls their lifecycle hooks.
    pub hook_order: Vec<usize>,
    /// [`Plan::hook_order`] in groups: one module's instances of one hierarchy level.
    /// Nest calls the hooks of a group one after the other and awaits them together
    /// (`await Promise.all(...)`) before the next group.
    pub hook_groups: Vec<Vec<usize>>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Key {
    module: usize,
    class: usize,
    role: Role,
}

struct Resolver<'g> {
    graph: &'g Graph,
    instances: Vec<Planned>,
    levels: Vec<usize>,
    done: HashMap<Key, Option<usize>>,
    stack: Vec<Key>,
    errors: Vec<WiringError>,
}

impl Graph {
    /// Scans and resolves the graph as `NestFactory.create()` does, or returns the
    /// errors Nest would throw. Scan errors stop everything (Nest never gets to
    /// resolve); every unresolvable constructor parameter is reported, where Nest
    /// reports the first one it meets.
    pub fn plan(&self) -> Result<Plan, Vec<WiringError>> {
        let mut order = Vec::new();
        let mut visited = Vec::new();
        self.scan(0, &[], &mut visited, &mut order)
            .map_err(|error| vec![error])?;

        // `scanModulesForDependencies`: providers, controllers and exports, module by
        // module.
        let mut errors = Vec::new();
        for &m in &order {
            let module = &self.modules[m];
            for (list, entries) in [
                (List::Providers, &module.providers),
                (List::Controllers, &module.controllers),
            ] {
                for (index, entry) in entries.iter().enumerate() {
                    if *entry == Entry::Undefined {
                        errors.push(WiringError::UndefinedEntry {
                            module: m,
                            list,
                            index,
                        });
                    }
                }
            }
            for (index, entry) in module.exports.iter().enumerate() {
                let known = match entry {
                    Entry::Undefined => {
                        errors.push(WiringError::UndefinedEntry {
                            module: m,
                            list: List::Exports,
                            index,
                        });
                        continue;
                    }
                    Entry::Defined(Export::Provider(class)) => module.provides(*class),
                    Entry::Defined(Export::Module(import)) => {
                        module.imports.contains(&Entry::Defined(*import))
                    }
                };
                if !known {
                    errors.push(WiringError::UnknownExport { module: m, index });
                }
            }
        }
        if !errors.is_empty() {
            return Err(errors);
        }

        let mut resolver = Resolver {
            graph: self,
            instances: Vec::new(),
            levels: Vec::new(),
            done: HashMap::new(),
            stack: Vec::new(),
            errors: Vec::new(),
        };
        for &m in &order {
            // `createInstancesOfDependencies`: providers, injectables, controllers.
            for class in ModuleDef::unique(&self.modules[m].providers) {
                resolver.instantiate(m, class, Role::Provider);
            }
            for &class in &self.modules[m].enhancers {
                resolver.instantiate(m, class, Role::Enhancer);
            }
            for &class in &self.modules[m].injectables {
                resolver.instantiate(m, class, Role::Injectable);
            }
            for class in ModuleDef::unique(&self.modules[m].controllers) {
                resolver.instantiate(m, class, Role::Controller);
            }
        }
        if !resolver.errors.is_empty() {
            return Err(resolver.errors);
        }
        let hook_groups = self.hook_groups(&order, &resolver);
        Ok(Plan {
            modules: order,
            instances: resolver.instances,
            hook_order: hook_groups.concat(),
            hook_groups,
        })
    }

    /// `DependenciesScanner.scanForModules`: depth first, one shared list of visited
    /// modules, each module added to the container before its imports.
    fn scan(
        &self,
        module: usize,
        scope: &[usize],
        visited: &mut Vec<usize>,
        order: &mut Vec<usize>,
    ) -> Result<(), WiringError> {
        if !order.contains(&module) {
            order.push(module);
        }
        visited.push(module);
        let mut inner_scope = scope.to_vec();
        inner_scope.push(module);
        for (index, entry) in self.modules[module].imports.iter().enumerate() {
            match entry {
                Entry::Undefined => {
                    return Err(WiringError::UndefinedModule {
                        module,
                        index,
                        scope: scope.to_vec(),
                    });
                }
                Entry::Defined(import) if visited.contains(import) => {}
                Entry::Defined(import) => self.scan(*import, &inner_scope, visited, order)?,
            }
        }
        Ok(())
    }

    /// `Injector.lookupComponentInImports`: the imports in order, depth first, one shared
    /// set of visited modules; below the first level only through modules that the
    /// importing module re-exports. The first module that both exports and provides the
    /// token wins.
    fn lookup_in_imports(
        &self,
        module: usize,
        token: usize,
        visited: &mut Vec<usize>,
        traversing: bool,
    ) -> Option<usize> {
        for related in ModuleDef::unique(&self.modules[module].imports) {
            if traversing && !self.modules[module].exports_item(Export::Module(related)) {
                continue;
            }
            if visited.contains(&related) {
                continue;
            }
            visited.push(related);
            let candidate = &self.modules[related];
            if candidate.exports_item(Export::Provider(token)) && candidate.provides(token) {
                return Some(related);
            }
            if let Some(found) = self.lookup_in_imports(related, token, visited, true) {
                return Some(found);
            }
        }
        None
    }

    /// `TopologyTree`: each module's depth is the length of the longest import path
    /// from the root (the root is 1), leaving out imports that close a cycle.
    fn distances(&self) -> Vec<usize> {
        fn visit(graph: &Graph, module: usize, seen: &mut Vec<usize>, order: &mut Vec<usize>) {
            seen.push(module);
            for child in ModuleDef::unique(&graph.modules[module].imports) {
                if !seen.contains(&child) {
                    visit(graph, child, seen, order);
                }
            }
            order.push(module);
        }
        let mut order = Vec::new();
        visit(self, 0, &mut Vec::new(), &mut order);
        order.reverse();
        let position = |m: usize| order.iter().position(|&o| o == m);
        let mut depth = vec![0; self.modules.len()];
        depth[0] = 1;
        for (i, &module) in order.iter().enumerate() {
            for child in ModuleDef::unique(&self.modules[module].imports) {
                if position(child).is_none_or(|p| p <= i) {
                    continue;
                }
                depth[child] = depth[child].max(depth[module] + 1);
            }
        }
        depth
    }

    /// `callModuleInitHook` for each module, deepest first (a stable sort of the
    /// container order); inside a module by hierarchy level, controllers before
    /// providers before injectables within a level.
    fn hook_groups(&self, order: &[usize], resolver: &Resolver<'_>) -> Vec<Vec<usize>> {
        let distance = self.distances();
        let mut modules = order.to_vec();
        modules.sort_by(|a, b| distance[*b].cmp(&distance[*a]));
        let mut hooks = Vec::new();
        for m in modules {
            let module = &self.modules[m];
            let instances: Vec<usize> = ModuleDef::unique(&module.controllers)
                .into_iter()
                .map(|class| (class, Role::Controller))
                .chain(
                    ModuleDef::unique(&module.providers)
                        .into_iter()
                        .map(|class| (class, Role::Provider)),
                )
                .chain(
                    module
                        .enhancers
                        .iter()
                        .map(|&class| (class, Role::Enhancer)),
                )
                .chain(
                    module
                        .injectables
                        .iter()
                        .map(|&class| (class, Role::Injectable)),
                )
                .filter_map(|(class, role)| {
                    resolver.done[&Key {
                        module: m,
                        class,
                        role,
                    }]
                })
                .collect();
            let mut levels: Vec<usize> = instances.iter().map(|&i| resolver.levels[i]).collect();
            levels.sort_unstable();
            levels.dedup();
            for level in levels {
                hooks.push(
                    instances
                        .iter()
                        .copied()
                        .filter(|&i| resolver.levels[i] == level)
                        .collect(),
                );
            }
        }
        hooks
    }
}

impl Resolver<'_> {
    /// Plans the instance of `class` declared in `module` and everything it needs.
    fn instantiate(&mut self, module: usize, class: usize, role: Role) -> Option<usize> {
        let key = Key {
            module,
            class,
            role,
        };
        if let Some(done) = self.done.get(&key) {
            return *done;
        }
        if self.stack.contains(&key) {
            self.errors.push(WiringError::Circular { class });
            return None;
        }
        self.stack.push(key);
        let graph = self.graph;
        let mut deps = Vec::new();
        let mut builtin = false;
        let mut ok = true;
        for (index, dep) in graph.classes[class].deps.iter().enumerate() {
            let unknown = WiringError::UnknownDependency {
                module,
                class,
                index,
            };
            let resolved = match dep {
                Dep::Undefined => {
                    self.errors.push(WiringError::UndefinedDependency {
                        module,
                        class,
                        index,
                    });
                    None
                }
                Dep::Global(_) => {
                    self.errors.push(unknown);
                    None
                }
                Dep::Builtin(_) => {
                    builtin = true;
                    continue;
                }
                // `lookupComponent`: a class cannot inject itself.
                Dep::Class(token) if *token == class => {
                    self.errors.push(unknown);
                    None
                }
                Dep::Class(token) => {
                    let host = if graph.modules[module].provides(*token) {
                        Some(module)
                    } else {
                        graph.lookup_in_imports(module, *token, &mut Vec::new(), false)
                    };
                    match host {
                        Some(host) => self.instantiate(host, *token, Role::Provider),
                        None => {
                            self.errors.push(unknown);
                            None
                        }
                    }
                }
            };
            match resolved {
                Some(instance) => deps.push(instance),
                None => ok = false,
            }
        }
        self.stack.pop();
        let planned = ok.then(|| {
            // A built-in provider is an instance without dependencies (level 1).
            let deepest = deps.iter().map(|&d| self.levels[d]).max().unwrap_or(0);
            let level = 1 + deepest.max(usize::from(builtin));
            self.instances.push(Planned {
                module,
                class,
                role,
                deps,
            });
            self.levels.push(level);
            self.instances.len() - 1
        });
        self.done.insert(key, planned);
        planned
    }
}

/// A lifecycle hook of a class: `onModuleInit()` or `onApplicationBootstrap()`.
pub type Hook = fn(&Instance) -> Result<Value, Thrown>;

/// How to build one class: generated code for its constructor (field initializers and
/// injected dependencies) and its lifecycle hooks.
pub struct Factory {
    construct: fn(&[Instance]) -> Result<Instance, Thrown>,
    on_module_init: Option<Hook>,
    on_application_bootstrap: Option<Hook>,
}

impl Factory {
    pub fn new(construct: fn(&[Instance]) -> Result<Instance, Thrown>) -> Self {
        Factory {
            construct,
            on_module_init: None,
            on_application_bootstrap: None,
        }
    }

    pub fn on_module_init(mut self, hook: Hook) -> Self {
        self.on_module_init = Some(hook);
        self
    }

    pub fn on_application_bootstrap(mut self, hook: Hook) -> Self {
        self.on_application_bootstrap = Some(hook);
        self
    }
}

/// The created application: every instance of the plan.
pub struct Container {
    plan: Plan,
    instances: Vec<Instance>,
}

impl Container {
    /// `NestFactory.create()` and `app.init()`: plans the graph, creates every instance
    /// and runs `onModuleInit`, then `onApplicationBootstrap`. `factories[i]` builds
    /// `graph.classes[i]`. An error is what Nest would print before exiting.
    pub fn start(graph: &Graph, factories: Vec<Factory>) -> Result<Container, String> {
        let plan = graph.plan().map_err(|errors| errors[0].message(graph))?;
        let _realm = realm::enter();
        let mut instances: Vec<Instance> = Vec::with_capacity(plan.instances.len());
        for planned in &plan.instances {
            let deps: Vec<Instance> = planned
                .deps
                .iter()
                .map(|&d| Arc::clone(&instances[d]))
                .collect();
            let instance = (factories[planned.class].construct)(&deps).map_err(|thrown| {
                format!(
                    "creating {} threw {}",
                    graph.classes[planned.class].name,
                    thrown.describe()
                )
            })?;
            instances.push(instance);
        }
        type HookOf = fn(&Factory) -> Option<Hook>;
        let hooks: [(&str, HookOf); 2] = [
            ("onModuleInit", |factory| factory.on_module_init),
            ("onApplicationBootstrap", |factory| {
                factory.on_application_bootstrap
            }),
        ];
        for (name, hook_of) in hooks {
            for group in &plan.hook_groups {
                // `await Promise.all(group.map(async (i) => i.hook()))`: every hook of
                // the group starts before any of them continues after an `await`.
                let mut called = Vec::new();
                for &i in group {
                    let class = plan.instances[i].class;
                    if let Some(hook) = hook_of(&factories[class]) {
                        called.push((class, hook(&instances[i])));
                    }
                }
                js::run_microtasks();
                for (class, outcome) in called {
                    let settled = match outcome {
                        Ok(Value::Promise(promise)) => promise.result().unwrap_or_else(|| {
                            Err(Thrown::unsupported("a hook that never settles".to_owned()))
                        }),
                        other => other,
                    };
                    settled.map_err(|thrown| {
                        format!(
                            "{}.{name}() threw {}",
                            graph.classes[class].name,
                            thrown.describe()
                        )
                    })?;
                }
            }
        }
        Ok(Container { plan, instances })
    }

    /// The instance of controller `class` in `module`.
    pub fn controller<T: Any + Send + Sync>(&self, module: usize, class: usize) -> Arc<T> {
        self.instance(module, class, Role::Controller)
    }

    /// The instance of `class` in `module` in the given role.
    pub fn instance<T: Any + Send + Sync>(
        &self,
        module: usize,
        class: usize,
        role: Role,
    ) -> Arc<T> {
        let index = self
            .plan
            .instances
            .iter()
            .position(|p| p.module == module && p.class == class && p.role == role)
            .expect("every class of a scanned module is planned");
        Arc::clone(&self.instances[index])
            .downcast::<T>()
            .expect("the generated code asks for the class's own type")
    }
}

/// Constructor argument `index`, as the class it was planned to be.
pub fn dep<T: Any + Send + Sync>(deps: &[Instance], index: usize) -> Arc<T> {
    Arc::clone(&deps[index])
        .downcast::<T>()
        .expect("the container passes the planned dependency")
}

/// `instance` as its own class, for its lifecycle hooks.
pub fn cast<T: Any + Send + Sync>(instance: &Instance) -> Arc<T> {
    Arc::clone(instance)
        .downcast::<T>()
        .expect("hooks are registered with the class they belong to")
}

/// A class field (`private cats: Cat[] = []`): a slot holding a JavaScript value.
#[derive(Debug)]
pub struct Field(Shared<Value>);

impl Field {
    pub fn new(value: Value) -> Self {
        Field(Shared::new(value))
    }

    /// `this.field`
    pub fn get(&self) -> Value {
        self.0.borrow().clone()
    }

    /// `this.field = value`
    pub fn set(&self, value: Value) {
        *self.0.borrow() = value;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Entry::{Defined as D, Undefined as U};

    /// Classes: 0 CatsService, 1 CatsController(CatsService), 2 LoggerService,
    /// 3 AuditService(LoggerService). Modules: 0 AppModule, 1 CatsModule, 2 SharedModule,
    /// 3 LoggerModule.
    fn classes() -> Vec<ClassDef> {
        vec![
            ClassDef::new("CatsService", vec![]),
            ClassDef::new("CatsController", vec![Dep::Class(0)]),
            ClassDef::new("LoggerService", vec![]),
            ClassDef::new("AuditService", vec![Dep::Class(2)]),
        ]
    }

    fn graph(modules: Vec<ModuleDef>) -> Graph {
        Graph {
            classes: classes(),
            modules,
        }
    }

    fn messages(graph: &Graph) -> Vec<String> {
        graph
            .plan()
            .unwrap_err()
            .iter()
            .map(|error| error.message(graph))
            .collect()
    }

    #[test]
    fn injectables_and_app_enhancers_are_instances_of_their_own() {
        // 4 RolesGuard(Reflector, CatsService): an injectable of CatsModule, and also
        // an APP_GUARD of AppModule, where CatsService is not visible.
        let mut g = graph(vec![
            ModuleDef::new("AppModule")
                .imports(vec![D(1)])
                .enhancers(vec![4]),
            ModuleDef::new("CatsModule")
                .providers(vec![D(0), D(4)])
                .controllers(vec![D(1)])
                .injectables(vec![4]),
        ]);
        g.classes.push(ClassDef::new(
            "RolesGuard",
            vec![Dep::Builtin("Reflector".into()), Dep::Class(0)],
        ));
        assert_eq!(
            messages(&g),
            vec![unknown_dependencies(&g, 4, 1, "AppModule", false)]
        );
        g.modules[0].enhancers.clear();
        let plan = g.plan().unwrap();
        let planned: Vec<(usize, usize, Role, Vec<usize>)> = plan
            .instances
            .iter()
            .map(|p| (p.module, p.class, p.role, p.deps.clone()))
            .collect();
        assert_eq!(
            planned,
            vec![
                (1, 0, Role::Provider, vec![]),
                (1, 4, Role::Provider, vec![0]),
                (1, 4, Role::Injectable, vec![0]),
                (1, 1, Role::Controller, vec![0]),
            ]
        );
    }

    #[test]
    fn own_providers_and_exported_providers_of_imports() {
        let g = graph(vec![
            ModuleDef::new("AppModule").imports(vec![D(1)]),
            ModuleDef::new("CatsModule")
                .imports(vec![D(3)])
                .providers(vec![D(0), D(3)])
                .controllers(vec![D(1)]),
            ModuleDef::new("SharedModule"),
            ModuleDef::new("LoggerModule")
                .providers(vec![D(2)])
                .exports(vec![Entry::Defined(Export::Provider(2))]),
        ]);
        let plan = g.plan().unwrap();
        assert_eq!(plan.modules, vec![0, 1, 3]);
        let planned: Vec<(usize, usize)> =
            plan.instances.iter().map(|p| (p.module, p.class)).collect();
        // CatsService, then AuditService after its LoggerService (declared in LoggerModule).
        assert_eq!(planned, vec![(1, 0), (3, 2), (1, 3), (1, 1)]);
    }

    #[test]
    fn a_provider_that_is_not_exported_is_not_visible() {
        let g = graph(vec![
            ModuleDef::new("AppModule").imports(vec![D(1)]),
            ModuleDef::new("CatsModule")
                .imports(vec![D(3)])
                .providers(vec![D(3)]),
            ModuleDef::new("SharedModule"),
            ModuleDef::new("LoggerModule").providers(vec![D(2)]),
        ]);
        let messages = messages(&g);
        assert_eq!(messages.len(), 1);
        assert!(
            messages[0].starts_with(
                "Nest can't resolve dependencies of the AuditService (?). Please make sure that the argument \
                 LoggerService at index [0] is available in the CatsModule module.\n\n\
                 Potential solutions:\n- Is CatsModule a valid NestJS module?\n"
            ),
            "{}",
            messages[0]
        );
    }

    #[test]
    fn re_exported_modules_are_searched_only_when_re_exported() {
        let logger_module = ModuleDef::new("LoggerModule")
            .providers(vec![D(2)])
            .exports(vec![Entry::Defined(Export::Provider(2))]);
        let reexporting = graph(vec![
            ModuleDef::new("AppModule")
                .imports(vec![D(2)])
                .providers(vec![D(3)]),
            ModuleDef::new("CatsModule"),
            ModuleDef::new("SharedModule")
                .imports(vec![D(3)])
                .exports(vec![Entry::Defined(Export::Module(3))]),
            logger_module.clone(),
        ]);
        assert!(reexporting.plan().is_ok());
        let not_reexporting = graph(vec![
            ModuleDef::new("AppModule")
                .imports(vec![D(2)])
                .providers(vec![D(3)]),
            ModuleDef::new("CatsModule"),
            ModuleDef::new("SharedModule").imports(vec![D(3)]),
            logger_module,
        ]);
        assert!(
            messages(&not_reexporting)[0].contains(
                "argument LoggerService at index [0] is available in the AppModule module"
            )
        );
    }

    #[test]
    fn providers_are_singletons_per_declaring_module() {
        let g = graph(vec![
            ModuleDef::new("AppModule")
                .imports(vec![D(1), D(2)])
                .providers(vec![D(2), D(2)]),
            ModuleDef::new("CatsModule").providers(vec![D(2)]),
            ModuleDef::new("SharedModule").imports(vec![D(1)]),
        ]);
        let plan = g.plan().unwrap();
        assert_eq!(plan.modules, vec![0, 1, 2]);
        assert_eq!(plan.instances.len(), 2, "{plan:?}");
    }

    #[test]
    fn self_injection_and_globals_are_unknown_and_undefined_is_undefined() {
        let mut g = graph(vec![ModuleDef::new("AppModule").providers(vec![
            D(0),
            D(2),
            D(3),
        ])]);
        g.classes[0].deps = vec![Dep::Class(2), Dep::Class(0)];
        g.classes[2].deps = vec![Dep::Global("Object".into()), Dep::Global("String".into())];
        g.classes[3].deps = vec![Dep::Undefined];
        let messages = messages(&g);
        assert_eq!(messages.len(), 4);
        assert!(messages[0].starts_with(
            "Nest can't resolve dependencies of the LoggerService (?, String). Please make sure that the argument \
             at index [0] is available in the current module.\n\nPotential solutions:\n- The dependency at index [0] \
             appears to be undefined at runtime\n"
        ), "{}", messages[0]);
        assert!(messages[1].starts_with(
            "Nest can't resolve dependencies of the LoggerService (Object, ?). Please make sure that the argument \
             String at index [1] is available in the AppModule module."
        ), "{}", messages[1]);
        assert!(messages[2].starts_with(
            "Nest can't resolve dependencies of the CatsService (LoggerService, ?). Please make sure that the \
             argument CatsService at index [1] is available in the AppModule module."
        ), "{}", messages[2]);
        assert!(messages[3].starts_with(
            "Nest can't resolve dependencies of the AuditService (?). Please make sure that the argument at index \
             [0] is available in the current module."
        ), "{}", messages[3]);
        assert!(messages[3].ends_with("see: https://docs.nestjs.com/faq/common-errors"));
    }

    #[test]
    fn scan_errors() {
        let g = graph(vec![
            ModuleDef::new("AppModule").imports(vec![D(1)]),
            ModuleDef::new("CatsModule").imports(vec![D(2), U]),
            ModuleDef::new("SharedModule"),
        ]);
        assert_eq!(
            g.plan().unwrap_err(),
            vec![WiringError::UndefinedModule {
                module: 1,
                index: 1,
                scope: vec![0]
            }]
        );
        let message = messages(&g).remove(0);
        assert!(message.starts_with(
            "Nest cannot create the CatsModule instance.\nThe module at index [1] of the CatsModule \"imports\" \
             array is undefined.\n"
        ));
        assert!(message.ends_with("\n\nScope [AppModule]"), "{message}");

        let g = graph(vec![
            ModuleDef::new("AppModule")
                .imports(vec![D(1)])
                .providers(vec![D(0), U])
                .exports(vec![
                    Entry::Defined(Export::Provider(2)),
                    Entry::Defined(Export::Module(1)),
                    Entry::Defined(Export::Module(2)),
                ]),
            ModuleDef::new("CatsModule"),
            ModuleDef::new("SharedModule"),
        ]);
        let messages = messages(&g);
        assert_eq!(messages.len(), 3);
        assert!(messages[0].contains(
            "The provider at index [1] of the AppModule \"providers\" array is undefined."
        ));
        assert_eq!(
            messages[1],
            "Nest cannot export a provider/module that is not a part of the currently processed module \
             (AppModule). Please verify whether the exported LoggerService is available in this particular \
             context.\n\nPossible Solutions:\n- Is LoggerService part of the relevant providers/imports within \
             AppModule?\n\nFor more common dependency resolution issues, see: \
             https://docs.nestjs.com/faq/common-errors\n"
        );
        assert!(messages[2].contains("the exported SharedModule is available"));
    }

    #[test]
    fn hooks_run_deepest_module_first_then_by_level() {
        // AppModule imports CatsModule and LoggerModule; CatsModule imports LoggerModule,
        // so LoggerModule is at depth 3 although AppModule imports it directly.
        let g = graph(vec![
            ModuleDef::new("AppModule")
                .imports(vec![D(3), D(1)])
                .controllers(vec![D(1)])
                .providers(vec![D(0)]),
            ModuleDef::new("CatsModule")
                .imports(vec![D(3)])
                .providers(vec![D(3)]),
            ModuleDef::new("SharedModule"),
            ModuleDef::new("LoggerModule")
                .providers(vec![D(2)])
                .exports(vec![Entry::Defined(Export::Provider(2))]),
        ]);
        assert_eq!(g.distances()[..], [1, 2, 0, 3]);
        let plan = g.plan().unwrap();
        let order: Vec<&str> = plan
            .hook_order
            .iter()
            .map(|&i| g.classes[plan.instances[i].class].name.as_str())
            .collect();
        // LoggerModule (3), CatsModule (2), AppModule (1): CatsService (level 1) before
        // CatsController (level 2) although controllers come first within a level.
        assert_eq!(
            order,
            [
                "LoggerService",
                "AuditService",
                "CatsService",
                "CatsController"
            ]
        );
    }

    #[test]
    fn a_cycle_is_reported_not_followed() {
        let mut g = graph(vec![
            ModuleDef::new("AppModule").providers(vec![D(0), D(2)]),
        ]);
        g.classes[0].deps = vec![Dep::Class(2)];
        g.classes[2].deps = vec![Dep::Class(0)];
        assert_eq!(
            g.plan().unwrap_err(),
            vec![WiringError::Circular { class: 0 }]
        );
    }

    #[test]
    fn the_container_builds_instances_and_runs_hooks_in_order() {
        struct Counter(Field);
        fn counter(_: &[Instance]) -> Result<Instance, Thrown> {
            Ok(Arc::new(Counter(Field::new(Value::Number(0.0)))))
        }
        struct Reader(Arc<Counter>, Field);
        fn reader(deps: &[Instance]) -> Result<Instance, Thrown> {
            Ok(Arc::new(Reader(dep(deps, 0), Field::new(Value::Undefined))))
        }
        let g = Graph {
            classes: vec![
                ClassDef::new("Counter", vec![]),
                ClassDef::new("Reader", vec![Dep::Class(0)]),
            ],
            modules: vec![
                ModuleDef::new("AppModule")
                    .providers(vec![D(0)])
                    .controllers(vec![D(1)]),
            ],
        };
        let container = Container::start(
            &g,
            vec![
                Factory::new(counter).on_module_init(|i| {
                    cast::<Counter>(i).0.set(Value::Number(41.0));
                    Ok(Value::Undefined)
                }),
                Factory::new(reader)
                    .on_module_init(|i| {
                        let reader = cast::<Reader>(i);
                        reader.1.set(reader.0.0.get());
                        Ok(Value::Undefined)
                    })
                    .on_application_bootstrap(|i| {
                        cast::<Reader>(i).0.0.set(Value::Number(42.0));
                        Ok(Value::Undefined)
                    }),
            ],
        )
        .unwrap();
        let reader: Arc<Reader> = container.controller(0, 1);
        assert!(reader.1.get().strict_equals(&Value::Number(41.0)));
        assert!(reader.0.0.get().strict_equals(&Value::Number(42.0)));
    }
}
