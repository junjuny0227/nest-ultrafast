//! Nest's dependency injection container, at run time.
//!
//! A translated application describes its modules and classes as a [`Graph`]: what the
//! `@Module()` metadata (static, or returned by a dynamic module's `forRoot()`) and the
//! constructors' `design:paramtypes` and `@Inject()` tokens say, nothing more. The
//! container then does what `NestFactory.create()` does with them:
//!
//! 1. **Scan** ([`Graph::plan`]): the modules reachable from the root, in Nest's container
//!    order (depth first, imports in array order, each module once; a dynamic module's own
//!    `imports` are inserted with it), with Nest's errors for an `undefined` import or
//!    entry and for an export the module does not have.
//! 2. **Resolve**: every provider and controller of every module gets its dependencies
//!    by token, with Nest's visibility rules (`Injector.lookupComponent`): the module's
//!    own providers first, then the providers that its imports export, depth first,
//!    through modules that the imports re-export, then the global modules. Providers are
//!    singletons per module that declares them; a class listed in two modules has two
//!    instances. A provider is a class (`useClass`), a value (`useValue`), a factory
//!    (`useFactory` with `inject`) or an alias (`useExisting`), under a class, string or
//!    symbol token; `@Optional()` dependencies that nothing provides are `undefined`.
//! 3. **Instantiate** ([`Container::start`]): dependencies first, then the lifecycle
//!    hooks `onModuleInit` and `onApplicationBootstrap` in Nest's order: global modules,
//!    then modules by distance from the root (deepest first), and inside a module by
//!    hierarchy level (classes without dependencies first), controllers before providers.
//!
//! The same [`Graph::plan`] runs in `nest-ultrafast build`, so wiring that Nest would
//! reject at startup fails the build, with Nest's own message ([`WiringError::message`]).
//! The generated code only adds what Rust needs to build each class (a [`Factory`]),
//! each value and each factory function ([`Code`]); everything about tokens, modules and
//! order is decided here.

use std::{
    any::Any,
    collections::HashMap,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};

use crate::{
    exception::Thrown,
    js::{self, Shared, TypeError, Value},
    realm,
};

/// An instance of a provider or controller class.
pub type Instance = Arc<dyn Any + Send + Sync>;

/// Calls method `name` of an instance with JavaScript arguments, or `None` when its class
/// has no such method. Generated per class, for calls through a token whose provider is
/// another class (`useClass`). A closure, so that the engine can give each class one
/// that knows the class's bytecode.
pub type Dispatch =
    Arc<dyn Fn(&Instance, &str, Vec<Value>) -> Option<Result<Value, Thrown>> + Send + Sync>;

/// What a provider gives the classes that inject it: an instance of a class (with the
/// way to call its methods by name), or a JavaScript value (`useValue`, `useFactory`, an
/// `@Optional()` dependency that nothing provides).
#[derive(Clone)]
pub enum Injected {
    Object {
        instance: Instance,
        dispatch: Option<Dispatch>,
    },
    Value(Value),
}

impl std::fmt::Debug for Injected {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Injected::Object { .. } => f.write_str("Object"),
            Injected::Value(value) => write!(f, "Value({value:?})"),
        }
    }
}

/// An entry of a `@Module()` array: a class, or `undefined` because the class was not
/// initialized yet when the decorator ran (a circular import between files).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Entry<T> {
    Defined(T),
    Undefined,
}

/// An injection token, or what `design:paramtypes` holds for a constructor parameter.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Token {
    /// A class (a class index): a provider's class, or a class used as a token.
    Class(usize),
    /// A string token: `@Inject('CONFIG')`, `{ provide: 'CONFIG', ... }`.
    Name(String),
    /// A symbol token: an index into [`Graph::symbols`].
    Symbol(usize),
    /// `undefined`: the class was not initialized yet when the decorator ran.
    Undefined,
    /// A global constructor TypeScript writes for a type that is not a class: `Object`
    /// for an interface, `String` for `string`, ... No provider has these tokens here.
    Global(String),
    /// A provider that Nest's own global core module exports to every module, such as
    /// `Reflector`. It always resolves; the generated code supplies it.
    Builtin(String),
}

/// A dependency: a constructor parameter, an `@Inject()` class property, or an entry
/// of a factory's `inject`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dep {
    pub token: Token,
    /// `@Optional()`, or `{ token, optional: true }` in `inject`.
    pub optional: bool,
    /// The property name of a property dependency (`@Inject(X) private x: T;`).
    pub key: Option<String>,
}

impl Dep {
    pub fn new(token: Token) -> Self {
        Dep {
            token,
            optional: false,
            key: None,
        }
    }

    pub fn class(class: usize) -> Self {
        Dep::new(Token::Class(class))
    }

    pub fn optional(mut self) -> Self {
        self.optional = true;
        self
    }

    pub fn property(mut self, key: &str) -> Self {
        self.key = Some(key.to_owned());
        self
    }
}

/// An entry of `exports`: a provider token, or a module (a module index; any module of
/// the same class matches, as Nest compares the class).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Export {
    Token(Token),
    Module(usize),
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

/// A provider or controller class: its constructor parameters, then its property
/// dependencies.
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

/// How a provider makes what it provides.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Provide {
    /// A class provider, or `useClass`: an instance of the class (a class index).
    Class(usize),
    /// `useValue`: the value of [`Code::values`]`[i]`.
    Value(usize),
    /// `useFactory`: [`Code::factories`]`[factory]` called with the `inject` dependencies.
    Factory { factory: usize, inject: Vec<Dep> },
    /// `useExisting`: whatever the token resolves to in the declaring module.
    Existing(Token),
}

/// An entry of `providers`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProviderDef {
    pub token: Token,
    pub provide: Provide,
}

impl ProviderDef {
    /// A class listed by itself: `providers: [CatsService]`.
    pub fn class(class: usize) -> Self {
        ProviderDef {
            token: Token::Class(class),
            provide: Provide::Class(class),
        }
    }

    pub fn new(token: Token, provide: Provide) -> Self {
        ProviderDef { token, provide }
    }
}

/// A module: a `@Module()` class, or one dynamic module object (`X.forRoot(...)`) with
/// the class's metadata and its own.
#[derive(Clone, Debug, Default)]
pub struct ModuleDef {
    pub name: String,
    /// The module class (`exports` name a module by its class). Defaults to `name`.
    pub metatype: String,
    /// `@Global()`, or `global: true` in a dynamic module.
    pub global: bool,
    pub imports: Vec<Entry<usize>>,
    /// How many of the last `imports` come from the dynamic module object: Nest
    /// inserts those into the container together with the module.
    pub dynamic_imports: usize,
    pub providers: Vec<Entry<ProviderDef>>,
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
            metatype: name.to_owned(),
            ..ModuleDef::default()
        }
    }

    pub fn metatype(mut self, metatype: &str) -> Self {
        self.metatype = metatype.to_owned();
        self
    }

    pub fn global(mut self, global: bool) -> Self {
        self.global = global;
        self
    }

    pub fn imports(mut self, entries: Vec<Entry<usize>>) -> Self {
        self.imports = entries;
        self
    }

    pub fn dynamic_imports(mut self, count: usize) -> Self {
        self.dynamic_imports = count;
        self
    }

    pub fn providers(mut self, entries: Vec<Entry<ProviderDef>>) -> Self {
        self.providers = entries;
        self
    }

    /// `providers` that are all classes listed by themselves.
    pub fn class_providers(self, entries: Vec<Entry<usize>>) -> Self {
        let providers = entries
            .into_iter()
            .map(|entry| match entry {
                Entry::Defined(class) => Entry::Defined(ProviderDef::class(class)),
                Entry::Undefined => Entry::Undefined,
            })
            .collect();
        self.providers(providers)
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

    fn defined<T: Clone>(entries: &[Entry<T>]) -> impl Iterator<Item = T> + '_ {
        entries.iter().filter_map(|entry| match entry {
            Entry::Defined(item) => Some(item.clone()),
            Entry::Undefined => None,
        })
    }

    /// `module.imports`, `module.controllers`: Nest keeps them in a `Set` or `Map`, so a
    /// repeated entry counts once, at its first position.
    fn unique(entries: &[Entry<usize>]) -> Vec<usize> {
        let mut unique = Vec::new();
        for item in ModuleDef::defined(entries) {
            if !unique.contains(&item) {
                unique.push(item);
            }
        }
        unique
    }

    /// The provider of `token`: Nest's `Map` keeps the last entry for a token.
    pub fn provider(&self, token: &Token) -> Option<(usize, &ProviderDef)> {
        self.providers
            .iter()
            .enumerate()
            .rev()
            .find_map(|(index, entry)| match entry {
                Entry::Defined(def) if def.token == *token => Some((index, def)),
                _ => None,
            })
    }

    /// The provider tokens, each once, at its first position (`Map` order).
    pub fn tokens(&self) -> Vec<Token> {
        let mut tokens: Vec<Token> = Vec::new();
        for def in ModuleDef::defined(&self.providers) {
            if !tokens.contains(&def.token) {
                tokens.push(def.token);
            }
        }
        tokens
    }

    fn provides(&self, token: &Token) -> bool {
        self.provider(token).is_some()
    }

    fn exports_token(&self, token: &Token) -> bool {
        self.exports
            .iter()
            .any(|entry| matches!(entry, Entry::Defined(Export::Token(t)) if t == token))
    }
}

/// What the application declares. `modules[0]` is the root module.
#[derive(Clone, Debug, Default)]
pub struct Graph {
    pub classes: Vec<ClassDef>,
    pub modules: Vec<ModuleDef>,
    /// The descriptions of the symbol tokens (`Symbol('CONFIG')`), by [`Token::Symbol`].
    pub symbols: Vec<String>,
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

/// Whose dependency a resolution error is about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Site {
    /// `classes[class].deps[dep]`.
    Class { class: usize, dep: usize },
    /// Dependency `dep` of the factory (its `inject`) or alias (its `useExisting`) at
    /// `modules[module].providers[entry]`.
    Provider {
        module: usize,
        entry: usize,
        dep: usize,
    },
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
    /// `UnknownDependenciesException`: the dependency at `site` (in `module`) has no
    /// provider that `module` can see, or is the provider's own token.
    UnknownDependency { module: usize, site: Site },
    /// `UndefinedDependencyException`: the dependency at `site` is `undefined`.
    UndefinedDependency { module: usize, site: Site },
    /// `CircularDependencyException`. Class tokens cannot form a cycle in a program that
    /// loads (one side is always `undefined` first), so this only guards the container
    /// (and catches aliases and factories that need each other).
    Circular { token: Token },
}

const COMMON_ERRORS: &str =
    "For more common dependency resolution issues, see: https://docs.nestjs.com/faq/common-errors";
const CIRCULAR_READ_MORE: &str = "https://docs.nestjs.com/fundamentals/circular-dependency";

impl Graph {
    /// `type.toString()` / `getInstanceName`: a class's name, a string as is, a symbol as
    /// `Symbol(description)`.
    pub fn token_name(&self, token: &Token) -> String {
        match token {
            Token::Class(c) => self.classes[*c].name.clone(),
            Token::Name(name) | Token::Global(name) | Token::Builtin(name) => name.clone(),
            Token::Symbol(s) => format!("Symbol({})", self.symbols[*s]),
            Token::Undefined => "undefined".to_owned(),
        }
    }

    /// The name of what has the dependencies at `site` (Nest's `wrapper.name`), the
    /// dependencies, and the one the site is about.
    fn site(&self, site: &Site) -> (String, Vec<Dep>, usize) {
        match site {
            Site::Class { class, dep } => (
                self.classes[*class].name.clone(),
                self.classes[*class].deps.clone(),
                *dep,
            ),
            Site::Provider { module, entry, dep } => {
                let Entry::Defined(def) = &self.modules[*module].providers[*entry] else {
                    unreachable!("an error is about a defined provider");
                };
                // An alias is a factory with `inject: [useExisting]`.
                let deps = match &def.provide {
                    Provide::Factory { inject, .. } => inject.clone(),
                    Provide::Existing(token) => vec![Dep::new(token.clone())],
                    _ => Vec::new(),
                };
                (self.token_name(&def.token), deps, *dep)
            }
        }
    }

    /// The dependency at `site`.
    pub fn site_dep(&self, site: &Site) -> Dep {
        match site {
            Site::Class { class, dep } => self.classes[*class].deps[*dep].clone(),
            Site::Provider { module, entry, dep } => {
                let Entry::Defined(def) = &self.modules[*module].providers[*entry] else {
                    unreachable!("an error is about a defined provider");
                };
                match &def.provide {
                    Provide::Factory { inject, .. } => inject[*dep].clone(),
                    Provide::Existing(token) => Dep::new(token.clone()),
                    _ => unreachable!("only factories and aliases have provider sites"),
                }
            }
        }
    }
}

impl WiringError {
    /// The message of the exception Nest 12 throws, verbatim (`@nestjs/core/errors/messages.js`).
    pub fn message(&self, graph: &Graph) -> String {
        let module_name = |m: usize| graph.modules[m].name.as_str();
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
                let token = match &graph.modules[*module].exports[*index] {
                    Entry::Defined(Export::Token(token)) => graph.token_name(token),
                    Entry::Defined(Export::Module(m)) => graph.modules[*m].name.clone(),
                    Entry::Undefined => "item".to_owned(),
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
            WiringError::UnknownDependency { module, site }
            | WiringError::UndefinedDependency { module, site } => unknown_dependencies(
                graph,
                site,
                module_name(*module),
                matches!(self, WiringError::UndefinedDependency { .. }),
            ),
            WiringError::Circular { token } => format!(
                "A circular dependency has been detected inside \"{}\". Please, make sure that each side of a \
                 bidirectional relationships are decorated with \"forwardRef()\". Note that circular relationships \
                 between custom providers (e.g., factories) are not supported since functions cannot be called more \
                 than once.",
                graph.token_name(token)
            ),
        }
    }
}

/// `getDependencyName(dependency, fallback, disambiguated)`: a class's name, a symbol's
/// `Symbol(...)`, a string (in quotes when `disambiguated`), else the fallback.
fn dependency_name(graph: &Graph, token: &Token, fallback: &str, disambiguated: bool) -> String {
    match token {
        Token::Undefined => fallback.to_owned(),
        Token::Name(name) if disambiguated => format!("\"{name}\""),
        token => graph.token_name(token),
    }
}

/// `UNKNOWN_DEPENDENCIES_MESSAGE(type, { index, name, dependencies, key }, moduleRef)`.
/// `undefined_context` is `UndefinedDependencyException`, whose context has no `name`.
fn unknown_dependencies(
    graph: &Graph,
    site: &Site,
    module_name: &str,
    undefined_context: bool,
) -> String {
    let (owner, deps, at) = graph.site(site);
    let dep = graph.site_dep(site);
    // The constructor parameters come first; a property dependency has no index.
    let index = dep.key.is_none().then_some(at);
    let import_type_issue = index.is_some()
        && (matches!(&dep.token, Token::Undefined)
            || matches!(&dep.token, Token::Global(name) if name == "Object"));
    let dependency = if undefined_context {
        "dependency".to_owned()
    } else {
        dependency_name(graph, &dep.token, "dependency", true)
    };
    let solutions = if import_type_issue {
        format!(
            "Potential solutions:\n\
             - The dependency at index [{}] appears to be undefined at runtime\n\
             - This commonly occurs when using 'import type' instead of 'import' for injectable classes\n\
             - Check your imports and change:\n  \
             \u{274c} import type {{ SomeService }} from './some.service';\n  \
             \u{2705} import {{ SomeService }} from './some.service';\n\
             - Ensure the imported class is decorated with @Injectable() or is a valid provider\n\
             - If using dynamic imports, ensure the class is available at runtime, not just for type checking\n\
             \n\
             {COMMON_ERRORS}",
            at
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
    let Some(index) = index else {
        let key = dep.key.as_deref().unwrap_or_default();
        return format!(
            "Nest can't resolve dependencies of the {owner}. Please make sure that the \"{key}\" property is \
             available in the current context.\n\n{solutions}"
        );
    };
    // `getDependencyName(dependency, '+', false)` for each constructor parameter (or
    // `inject` entry), `?` for the missing one.
    let mut names: Vec<String> = deps
        .iter()
        .filter(|d| d.key.is_none())
        .map(|d| dependency_name(graph, &d.token, "+", false))
        .collect();
    names[index] = "?".to_owned();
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
    format!(
        "Nest can't resolve dependencies of the {owner} ({}). Please make sure that the argument{token} at index \
         [{index}] is available in the {context} module.\n\n{solutions}",
        names.join(", ")
    )
}

/// How a planned instance is made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Make {
    /// `new Class(...)` (a class index): [`Code::classes`].
    Class(usize),
    /// `useValue`: [`Code::values`].
    Value(usize),
    /// `useFactory`: [`Code::factories`].
    Factory(usize),
}

/// What one dependency of a planned instance gets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arg {
    /// Another planned instance (an index into [`Plan::instances`]).
    Instance(usize),
    /// `undefined`: an `@Optional()` dependency that nothing provides.
    Undefined,
    /// A provider of Nest's core module ([`Token::Builtin`]); the generated code has it.
    Builtin,
}

/// One instance to create: what makes it, the module that declares it, and what each of
/// its dependencies gets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Planned {
    pub module: usize,
    pub role: Role,
    pub make: Make,
    /// One per dependency of the class (constructor parameters, then properties) or of
    /// the factory's `inject`.
    pub args: Vec<Arg>,
}

impl Planned {
    /// The class, for an instance of a class.
    pub fn class(&self) -> Option<usize> {
        match self.make {
            Make::Class(class) => Some(class),
            _ => None,
        }
    }
}

/// The result of resolving a [`Graph`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    /// Modules in Nest's container order. Routes are registered in this order.
    pub modules: Vec<usize>,
    /// Modules in the order their `onModuleInit` hooks run (`callModuleInitHook`). A
    /// module class's own hook runs after those of the module's providers, so this is
    /// also the order in which modules mount middleware there.
    pub init_modules: Vec<usize>,
    /// Every instance, each after its dependencies.
    pub instances: Vec<Planned>,
    /// Class instances in the order Nest calls their lifecycle hooks.
    pub hook_order: Vec<usize>,
    /// Class instances in the order of `DiscoveryService`: the providers of every
    /// module (container order, `providers` order, aliases left out), then the
    /// controllers of every module. Packages that look for decorated methods
    /// (`@OnEvent()`) walk them in this order ([`discovered`]).
    pub discovery: Vec<usize>,
    /// [`Plan::hook_order`] in groups: one module's instances of one hierarchy level.
    /// Nest calls the hooks of a group one after the other and awaits them together
    /// (`await Promise.all(...)`) before the next group.
    pub hook_groups: Vec<Vec<usize>>,
    /// The groups of the shutdown hooks (`onModuleDestroy`, `beforeApplicationShutdown`,
    /// `onApplicationShutdown`): the modules in the reverse of the init order, and in
    /// each module the hierarchy levels from the highest down (`'DESC'`). Nest awaits
    /// each group with `Promise.allSettled`.
    pub shutdown_groups: Vec<Vec<usize>>,
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct Key {
    module: usize,
    /// The provider's token, or the class of a controller, injectable or enhancer.
    item: Token,
    role: Role,
}

struct Resolver<'g> {
    graph: &'g Graph,
    /// The scanned modules' imports with the global modules bound (`bindGlobalScope`).
    imports: Vec<Vec<usize>>,
    instances: Vec<Planned>,
    levels: Vec<usize>,
    done: HashMap<Key, Option<usize>>,
    stack: Vec<Key>,
    errors: Vec<WiringError>,
}

impl Graph {
    /// Scans and resolves the graph as `NestFactory.create()` does, or returns the
    /// errors Nest would throw. Scan errors stop everything (Nest never gets to
    /// resolve); every unresolvable dependency is reported, where Nest reports the first
    /// one it meets.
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
            for (index, entry) in module.providers.iter().enumerate() {
                if *entry == Entry::Undefined {
                    errors.push(WiringError::UndefinedEntry {
                        module: m,
                        list: List::Providers,
                        index,
                    });
                }
            }
            for (index, entry) in module.controllers.iter().enumerate() {
                if *entry == Entry::Undefined {
                    errors.push(WiringError::UndefinedEntry {
                        module: m,
                        list: List::Controllers,
                        index,
                    });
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
                    Entry::Defined(Export::Token(token)) => module.provides(token),
                    // `validateExportedProvider`: the class of one of the imports.
                    Entry::Defined(Export::Module(export)) => ModuleDef::defined(&module.imports)
                        .any(|import| {
                            self.modules[import].metatype == self.modules[*export].metatype
                        }),
                };
                if !known {
                    errors.push(WiringError::UnknownExport { module: m, index });
                }
            }
        }
        if !errors.is_empty() {
            return Err(errors);
        }

        // `bindGlobalScope`: every global module becomes the last import of every other
        // module.
        let globals: Vec<usize> = order
            .iter()
            .copied()
            .filter(|&m| self.modules[m].global)
            .collect();
        let mut imports = vec![Vec::new(); self.modules.len()];
        for &m in &order {
            let mut list = ModuleDef::unique(&self.modules[m].imports);
            for &global in &globals {
                if global != m && !list.contains(&global) {
                    list.push(global);
                }
            }
            imports[m] = list;
        }

        let mut resolver = Resolver {
            graph: self,
            imports,
            instances: Vec::new(),
            levels: Vec::new(),
            done: HashMap::new(),
            stack: Vec::new(),
            errors: Vec::new(),
        };
        for &m in &order {
            // `createInstancesOfDependencies`: providers, injectables, controllers.
            for token in self.modules[m].tokens() {
                resolver.instantiate(m, token, Role::Provider);
            }
            for &class in &self.modules[m].enhancers {
                resolver.instantiate(m, Token::Class(class), Role::Enhancer);
            }
            for &class in &self.modules[m].injectables {
                resolver.instantiate(m, Token::Class(class), Role::Injectable);
            }
            for class in ModuleDef::unique(&self.modules[m].controllers) {
                resolver.instantiate(m, Token::Class(class), Role::Controller);
            }
        }
        if !resolver.errors.is_empty() {
            return Err(resolver.errors);
        }
        let by_module = self.hook_groups(&order, &resolver);
        let hook_groups = by_module.concat();
        let discovery = self.discovery(&order, &resolver);
        let shutdown_groups = by_module
            .iter()
            .rev()
            .flat_map(|levels| levels.iter().rev().cloned())
            .collect();
        Ok(Plan {
            init_modules: self.init_order(&order),
            modules: order,
            instances: resolver.instances,
            discovery,
            hook_order: hook_groups.concat(),
            hook_groups,
            shutdown_groups,
        })
    }

    /// `NestContainer.addModule`: a module is added to the container once; a dynamic
    /// module adds the modules of its own `imports` with it (`addDynamicModules`, which
    /// inserts them together, level by level).
    fn insert(&self, module: usize, order: &mut Vec<usize>) {
        if order.contains(&module) {
            return;
        }
        order.push(module);
        let mut level = vec![module];
        while !level.is_empty() {
            let mut next = Vec::new();
            for m in level {
                let def = &self.modules[m];
                let start = def.imports.len() - def.dynamic_imports.min(def.imports.len());
                for entry in &def.imports[start..] {
                    if let Entry::Defined(import) = entry
                        && !order.contains(import)
                    {
                        order.push(*import);
                        next.push(*import);
                    }
                }
            }
            level = next;
        }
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
        self.insert(module, order);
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

    /// `module.exports.has(related.metatype)`: `module` re-exports the module `related`.
    fn exports_module(&self, module: usize, related: usize) -> bool {
        self.modules[module].exports.iter().any(|entry| {
            matches!(entry, Entry::Defined(Export::Module(m))
                if self.modules[*m].metatype == self.modules[related].metatype)
        })
    }

    /// `TopologyTree`: each module's depth is the length of the longest import path
    /// from the root (the root is 1), leaving out imports that close a cycle. A global
    /// module's distance is the largest number, so its hooks run first.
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
        for (m, module) in self.modules.iter().enumerate() {
            if module.global {
                depth[m] = usize::MAX;
            }
        }
        depth
    }

    /// The modules in the order Nest calls their `onModuleInit` hooks: deepest first,
    /// a stable sort of the container order by distance from the root.
    fn init_order(&self, order: &[usize]) -> Vec<usize> {
        let distance = self.distances();
        let mut modules = order.to_vec();
        modules.sort_by(|a, b| distance[*b].cmp(&distance[*a]));
        modules
    }

    /// `DiscoveryService.getProviders()`, then `getControllers()`: class instances only
    /// (a value has no decorated methods), aliases left out.
    fn discovery(&self, order: &[usize], resolver: &Resolver<'_>) -> Vec<usize> {
        let mut found = Vec::new();
        let mut push = |key: Key| {
            if let Some(Some(i)) = resolver.done.get(&key)
                && resolver.instances[*i].class().is_some()
            {
                found.push(*i);
            }
        };
        for &m in order {
            let module = &self.modules[m];
            for token in module.tokens() {
                if matches!(module.provider(&token), Some((_, def)) if matches!(def.provide, Provide::Existing(_)))
                {
                    continue;
                }
                push(Key {
                    module: m,
                    item: token,
                    role: Role::Provider,
                });
            }
        }
        for &m in order {
            for class in ModuleDef::unique(&self.modules[m].controllers) {
                push(Key {
                    module: m,
                    item: Token::Class(class),
                    role: Role::Controller,
                });
            }
        }
        found
    }

    /// `callModuleInitHook` for each module, deepest first (a stable sort of the
    /// container order); inside a module by hierarchy level, controllers before
    /// providers before injectables within a level. Only class instances have hooks;
    /// aliases are not instances of their own. One list of level groups per module.
    fn hook_groups(&self, order: &[usize], resolver: &Resolver<'_>) -> Vec<Vec<Vec<usize>>> {
        let mut hooks = Vec::new();
        for m in self.init_order(order) {
            let module = &self.modules[m];
            let providers = module
                .tokens()
                .into_iter()
                .filter(|token| {
                    !matches!(module.provider(token), Some((_, def)) if matches!(def.provide, Provide::Existing(_)))
                })
                .map(|token| (token, Role::Provider));
            let mut keys: Vec<(Token, Role)> = ModuleDef::unique(&module.controllers)
                .into_iter()
                .map(|class| (Token::Class(class), Role::Controller))
                .collect();
            keys.extend(providers);
            keys.extend(
                module
                    .enhancers
                    .iter()
                    .map(|&class| (Token::Class(class), Role::Enhancer)),
            );
            keys.extend(
                module
                    .injectables
                    .iter()
                    .map(|&class| (Token::Class(class), Role::Injectable)),
            );
            let mut instances: Vec<usize> = Vec::new();
            for (item, role) in keys {
                let key = Key {
                    module: m,
                    item,
                    role,
                };
                if let Some(Some(i)) = resolver.done.get(&key)
                    && resolver.instances[*i].class().is_some()
                    && !instances.contains(i)
                {
                    instances.push(*i);
                }
            }
            let mut levels: Vec<usize> = instances.iter().map(|&i| resolver.levels[i]).collect();
            levels.sort_unstable();
            levels.dedup();
            hooks.push(
                levels
                    .into_iter()
                    .map(|level| {
                        instances
                            .iter()
                            .copied()
                            .filter(|&i| resolver.levels[i] == level)
                            .collect()
                    })
                    .collect(),
            );
        }
        hooks
    }
}

impl Resolver<'_> {
    /// `Injector.lookupComponentInImports`: the imports in order (the global modules
    /// last), depth first, one shared set of visited modules; below the first level only
    /// through modules that the importing module re-exports. The first module that both
    /// exports and provides the token wins.
    fn lookup_in_imports(
        &self,
        module: usize,
        token: &Token,
        visited: &mut Vec<usize>,
        traversing: bool,
    ) -> Option<usize> {
        let graph = self.graph;
        for &related in &self.imports[module] {
            if traversing && !graph.exports_module(module, related) {
                continue;
            }
            if visited.contains(&related) {
                continue;
            }
            visited.push(related);
            let candidate = &graph.modules[related];
            if candidate.exports_token(token) && candidate.provides(token) {
                return Some(related);
            }
            if let Some(found) = self.lookup_in_imports(related, token, visited, true) {
                return Some(found);
            }
        }
        None
    }

    /// `lookupComponent`: the module that provides `token` to `module`.
    fn host(&self, module: usize, token: &Token) -> Option<usize> {
        if self.graph.modules[module].provides(token) {
            Some(module)
        } else {
            self.lookup_in_imports(module, token, &mut Vec::new(), false)
        }
    }

    /// Resolves one dependency of what `owner_token` names (the token of the provider,
    /// `None` for an `APP_*` enhancer), declared in `module`. `Err(())` after an error.
    fn resolve(
        &mut self,
        module: usize,
        owner_token: Option<&Token>,
        dep: &Dep,
        site: Site,
    ) -> Result<Arg, ()> {
        let unknown = WiringError::UnknownDependency {
            module,
            site: site.clone(),
        };
        let found = match &dep.token {
            Token::Undefined => {
                if dep.optional {
                    return Ok(Arg::Undefined);
                }
                self.errors
                    .push(WiringError::UndefinedDependency { module, site });
                return Err(());
            }
            Token::Builtin(_) => return Ok(Arg::Builtin),
            Token::Global(_) => None,
            // `lookupComponent`: a provider cannot inject its own token.
            token if Some(token) == owner_token => None,
            token => self.host(module, token),
        };
        match found {
            Some(host) => match self.instantiate(host, dep.token.clone(), Role::Provider) {
                Some(instance) => Ok(Arg::Instance(instance)),
                None => Err(()),
            },
            None if dep.optional => Ok(Arg::Undefined),
            None => {
                self.errors.push(unknown);
                Err(())
            }
        }
    }

    /// Plans what `item` is in `module` (a provider's token, or the class of a
    /// controller, injectable or enhancer) and everything it needs.
    fn instantiate(&mut self, module: usize, item: Token, role: Role) -> Option<usize> {
        let key = Key {
            module,
            item: item.clone(),
            role,
        };
        if let Some(done) = self.done.get(&key) {
            return *done;
        }
        if self.stack.contains(&key) {
            self.errors.push(WiringError::Circular { token: item });
            return None;
        }
        let graph = self.graph;
        // What to make, its dependencies (with where each one is declared), and the
        // token it is registered under.
        let (make, deps, owner_token): (Make, Vec<(Dep, Site)>, Option<Token>) = match role {
            Role::Provider => {
                let (entry, def) = graph.modules[module]
                    .provider(&item)
                    .expect("a provider is planned in a module that provides it");
                match &def.provide {
                    Provide::Class(class) => (
                        Make::Class(*class),
                        class_deps(graph, *class),
                        Some(item.clone()),
                    ),
                    Provide::Value(value) => {
                        self.instances.push(Planned {
                            module,
                            role,
                            make: Make::Value(*value),
                            args: Vec::new(),
                        });
                        // A value is resolved from the start: hierarchy level 0.
                        self.levels.push(0);
                        let index = self.instances.len() - 1;
                        self.done.insert(key, Some(index));
                        return Some(index);
                    }
                    Provide::Factory { factory, inject } => (
                        Make::Factory(*factory),
                        inject
                            .iter()
                            .enumerate()
                            .map(|(dep, d)| (d.clone(), Site::Provider { module, entry, dep }))
                            .collect(),
                        Some(item.clone()),
                    ),
                    Provide::Existing(target) => {
                        // An alias hands out what it stands for (`getAliasedWrapper`).
                        let site = Site::Provider {
                            module,
                            entry,
                            dep: 0,
                        };
                        self.stack.push(key.clone());
                        let resolved =
                            self.resolve(module, Some(&item), &Dep::new(target.clone()), site);
                        self.stack.pop();
                        let index = match resolved {
                            Ok(Arg::Instance(index)) => Some(index),
                            _ => None,
                        };
                        self.done.insert(key, index);
                        return index;
                    }
                }
            }
            _ => {
                let Token::Class(class) = item else {
                    unreachable!("controllers, injectables and enhancers are classes");
                };
                let owner = (role != Role::Enhancer).then(|| item.clone());
                (Make::Class(class), class_deps(graph, class), owner)
            }
        };
        self.stack.push(key.clone());
        let mut args = Vec::new();
        let mut ok = true;
        // Properties are resolved once the constructor's parameters are.
        for property in [false, true] {
            if property && !ok {
                break;
            }
            for (dep, site) in deps.iter().filter(|(d, _)| d.key.is_some() == property) {
                match self.resolve(module, owner_token.as_ref(), dep, site.clone()) {
                    Ok(arg) => args.push(arg),
                    Err(()) => ok = false,
                }
            }
        }
        self.stack.pop();
        let planned = ok.then(|| {
            // Before @nestjs/core 12.4.1 the level counts the constructor's parameters
            // only (`depth + 1`), not the `@Inject()` properties, which come after them.
            let counted = if crate::releases::get().property_hierarchy {
                args.len()
            } else {
                deps.iter().filter(|(d, _)| d.key.is_none()).count()
            };
            // A built-in provider is an instance without dependencies (level 1).
            let deepest = args[..counted]
                .iter()
                .filter_map(|arg| match arg {
                    Arg::Instance(i) => Some(self.levels[*i]),
                    Arg::Builtin => Some(1),
                    Arg::Undefined => None,
                })
                .max()
                .unwrap_or(0);
            let level = 1 + deepest;
            self.instances.push(Planned {
                module,
                role,
                make,
                args,
            });
            self.levels.push(level);
            self.instances.len() - 1
        });
        self.done.insert(key, planned);
        planned
    }
}

/// A class's dependencies with their sites.
fn class_deps(graph: &Graph, class: usize) -> Vec<(Dep, Site)> {
    graph.classes[class]
        .deps
        .iter()
        .enumerate()
        .map(|(dep, d)| (d.clone(), Site::Class { class, dep }))
        .collect()
}

/// A lifecycle hook of a class: `onModuleInit()`, `onApplicationBootstrap()` or
/// `onModuleDestroy()`.
pub type Hook = Arc<dyn Fn(&Instance) -> Result<Value, Thrown> + Send + Sync>;
/// A shutdown hook that gets the signal: `beforeApplicationShutdown(signal)` or
/// `onApplicationShutdown(signal)`.
pub type SignalHook = Arc<dyn Fn(&Instance, Value) -> Result<Value, Thrown> + Send + Sync>;
/// Creates an instance from its dependencies.
pub type Construct = Arc<dyn Fn(&[Injected]) -> Result<Instance, Thrown> + Send + Sync>;

/// How to build one class: generated code for its constructor (field initializers and
/// injected dependencies), its lifecycle hooks, and its methods by name.
pub struct Factory {
    construct: Construct,
    on_module_init: Option<Hook>,
    on_application_bootstrap: Option<Hook>,
    shutdown: ShutdownHooks,
    dispatch: Option<Dispatch>,
}

/// The shutdown hooks of a class.
#[derive(Clone, Default)]
struct ShutdownHooks {
    on_module_destroy: Option<Hook>,
    before_application_shutdown: Option<SignalHook>,
    on_application_shutdown: Option<SignalHook>,
}

/// The three steps of Nest's shutdown that call hooks, in their order. Between the
/// second and the third, the HTTP server closes (`dispose()`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShutdownPhase {
    /// `callDestroyHook()`: `onModuleDestroy()`
    Destroy,
    /// `callBeforeShutdownHook(signal)`: `beforeApplicationShutdown(signal)`
    BeforeShutdown,
    /// `callShutdownHook(signal)`: `onApplicationShutdown(signal)`
    Shutdown,
}

impl ShutdownPhase {
    fn hook_name(self) -> &'static str {
        match self {
            ShutdownPhase::Destroy => "onModuleDestroy",
            ShutdownPhase::BeforeShutdown => "beforeApplicationShutdown",
            ShutdownPhase::Shutdown => "onApplicationShutdown",
        }
    }
}

/// A shutdown hook of `class` that threw or rejected: Nest's `Logger.error(reason,
/// reason?.stack)` (the error as `util.inspect` prints it, then its stack, both without
/// V8's frames). An error whose text is not reproduced, or a thrown value that is no
/// error, gets the binary's own line instead (docs/diagnostics.md#known-differences).
fn hook_failed(class: &str, phase: ShutdownPhase, thrown: Thrown) {
    let thrown = Arc::new(thrown);
    if thrown.printed().is_some() {
        let args = vec![
            Value::from_object(js::Object::caught(Arc::clone(&thrown))),
            Value::from_object(js::Object::caught_stack(Arc::clone(&thrown))),
        ];
        if crate::log::call(crate::log::Level::Error, None, false, args).is_ok() {
            return;
        }
    }
    eprintln!(
        "nest-ultrafast: {class}.{}() threw {}",
        phase.hook_name(),
        thrown.report()
    );
}

impl Factory {
    pub fn new(
        construct: impl Fn(&[Injected]) -> Result<Instance, Thrown> + Send + Sync + 'static,
    ) -> Self {
        Factory {
            construct: Arc::new(construct),
            on_module_init: None,
            on_application_bootstrap: None,
            shutdown: ShutdownHooks::default(),
            dispatch: None,
        }
    }

    pub fn on_module_destroy(
        mut self,
        hook: impl Fn(&Instance) -> Result<Value, Thrown> + Send + Sync + 'static,
    ) -> Self {
        self.shutdown.on_module_destroy = Some(Arc::new(hook));
        self
    }

    pub fn before_application_shutdown(
        mut self,
        hook: impl Fn(&Instance, Value) -> Result<Value, Thrown> + Send + Sync + 'static,
    ) -> Self {
        self.shutdown.before_application_shutdown = Some(Arc::new(hook));
        self
    }

    pub fn on_application_shutdown(
        mut self,
        hook: impl Fn(&Instance, Value) -> Result<Value, Thrown> + Send + Sync + 'static,
    ) -> Self {
        self.shutdown.on_application_shutdown = Some(Arc::new(hook));
        self
    }

    pub fn on_module_init(
        mut self,
        hook: impl Fn(&Instance) -> Result<Value, Thrown> + Send + Sync + 'static,
    ) -> Self {
        self.on_module_init = Some(Arc::new(hook));
        self
    }

    pub fn on_application_bootstrap(
        mut self,
        hook: impl Fn(&Instance) -> Result<Value, Thrown> + Send + Sync + 'static,
    ) -> Self {
        self.on_application_bootstrap = Some(Arc::new(hook));
        self
    }

    pub fn dispatch(
        mut self,
        dispatch: impl Fn(&Instance, &str, Vec<Value>) -> Option<Result<Value, Thrown>>
        + Send
        + Sync
        + 'static,
    ) -> Self {
        self.dispatch = Some(Arc::new(dispatch));
        self
    }
}

/// A `useValue` expression, evaluated once at startup.
pub type ValueFn = Box<dyn Fn() -> Result<Value, Thrown>>;
/// A `useFactory` function, called with the values of its `inject` list.
pub type FactoryFn = Box<dyn Fn(Vec<Value>) -> Result<Value, Thrown>>;

/// The generated code the container calls: `classes[i]` builds `graph.classes[i]`.
#[derive(Default)]
pub struct Code {
    pub classes: Vec<Factory>,
    pub values: Vec<ValueFn>,
    pub factories: Vec<FactoryFn>,
}

impl Code {
    pub fn classes(classes: Vec<Factory>) -> Self {
        Code {
            classes,
            ..Code::default()
        }
    }
}

/// Why [`Container::create`] failed: what the binary prints, and the error Nest's
/// `create()` rejects with under `abortOnError: false` (what a constructor, a factory or
/// the application's logger threw; `None` for an error of Nest's own, such as a
/// dependency it cannot resolve).
#[derive(Debug)]
pub struct CreateError {
    pub message: String,
    pub thrown: Option<Box<Thrown>>,
}

impl From<String> for CreateError {
    fn from(message: String) -> Self {
        CreateError {
            message,
            thrown: None,
        }
    }
}

impl From<CreateError> for String {
    fn from(error: CreateError) -> Self {
        error.message
    }
}

/// Why [`Container::initialize`] failed.
#[derive(Debug)]
pub enum InitError {
    /// A lifecycle hook threw: Nest's message.
    Hook(String),
    /// The application's own logger threw, while Nest wrote one of its lines.
    Logger(Thrown),
}

/// The created application: every instance of the plan.
pub struct Container {
    plan: Plan,
    instances: Vec<Injected>,
    /// The shutdown hooks of each class (`graph.classes` order) and the class names.
    shutdown: Vec<(String, ShutdownHooks)>,
    /// The `onModuleInit` and `onApplicationBootstrap` hooks of each class, and the
    /// class names, until [`Container::init`] runs them.
    init: Vec<(String, Option<Hook>, Option<Hook>)>,
}

/// Runs `done` in the job that settles the last promise of `outcomes`, if none is rejected.
fn when_fulfilled<'a>(outcomes: impl Iterator<Item = &'a Result<Value, Thrown>>, done: fn()) {
    let pending: Vec<_> = outcomes
        .filter_map(|outcome| match outcome {
            Ok(Value::Promise(promise)) => Some(Arc::clone(promise)),
            _ => None,
        })
        .collect();
    let left = Arc::new(AtomicUsize::new(pending.len()));
    for promise in pending {
        let left = Arc::clone(&left);
        promise.then(move |settled| {
            if settled.is_ok() && left.fetch_sub(1, Ordering::Relaxed) == 1 {
                done();
            }
        });
    }
}

impl Container {
    /// `NestFactory.create()` and `app.init()`: plans the graph, creates every instance
    /// and runs `onModuleInit`, then `onApplicationBootstrap`. An error is what Nest
    /// would print before exiting.
    pub fn start(graph: &Graph, code: Code) -> Result<Container, String> {
        let container = Container::create(graph, code)?;
        container.init()?;
        Ok(container)
    }

    /// `NestFactory.create()`: plans the graph and creates every instance. The lifecycle
    /// hooks wait for [`Container::init`].
    pub fn create(graph: &Graph, code: Code) -> Result<Container, CreateError> {
        let plan = graph.plan().map_err(|errors| errors[0].message(graph))?;
        let mut realm = Some(realm::enter());
        let mut instances: Vec<Injected> = Vec::with_capacity(plan.instances.len());
        for planned in &plan.instances {
            let args: Vec<Injected> = planned
                .args
                .iter()
                .map(|arg| match arg {
                    Arg::Instance(i) => instances[*i].clone(),
                    Arg::Undefined | Arg::Builtin => Injected::Value(Value::Undefined),
                })
                .collect();
            let (what, made) = match &planned.make {
                Make::Class(class) => {
                    let factory = &code.classes[*class];
                    take_constructed();
                    let made = (factory.construct)(&args).map(|instance| Injected::Object {
                        instance,
                        dispatch: factory.dispatch.clone(),
                    });
                    // What the constructor's code asked to do with the instance once it
                    // exists (`passport.use(name, this)` of a strategy's `super()`).
                    let pending = take_constructed();
                    if let Ok(made) = &made {
                        for then in pending {
                            then(made);
                        }
                    }
                    (graph.classes[*class].name.clone(), made)
                }
                Make::Value(value) => (
                    "a value".to_owned(),
                    (code.values[*value])().map(Injected::Value),
                ),
                Make::Factory(factory) => {
                    let values = args
                        .into_iter()
                        .map(|arg| match arg {
                            Injected::Value(value) => value,
                            // The build lets the factory only call its methods by name.
                            object @ Injected::Object { .. } => {
                                Value::from_object(crate::js::Object::injected(object))
                            }
                        })
                        .collect();
                    // `instance = await factory(...deps)`
                    let made = (code.factories[*factory])(values).and_then(|value| match value {
                        Value::Promise(promise) => {
                            js::run_microtasks();
                            crate::io::wait(&promise, &mut realm);
                            promise.result().unwrap_or_else(|| {
                                Err(Thrown::unsupported(
                                    "a factory that never settles".to_owned(),
                                ))
                            })
                        }
                        value => Ok(value),
                    });
                    ("a factory".to_owned(), made.map(Injected::Value))
                }
            };
            let made = made.map_err(|thrown| CreateError {
                message: format!("creating {what} threw {}", thrown.report()),
                thrown: Some(Box::new(thrown)),
            })?;
            instances.push(made);
        }
        // `InstanceLoader`'s lines, once every module's instances are created.
        crate::log::nest_modules(
            plan.modules
                .iter()
                .map(|&m| graph.modules[m].name.clone())
                .collect(),
        )
        .map_err(|thrown| CreateError {
            message: format!("the application's logger threw {}", thrown.report()),
            thrown: Some(Box::new(thrown)),
        })?;
        // What `DiscoveryService` finds, for the hooks that look for it.
        set_discovered(
            plan.discovery
                .iter()
                .filter_map(|&i| {
                    Some((
                        plan.instances[i].class()?,
                        instances[i].clone(),
                        plan.instances[i].role == Role::Controller,
                    ))
                })
                .collect(),
        );
        let shutdown = graph
            .classes
            .iter()
            .zip(&code.classes)
            .map(|(class, factory)| (class.name.clone(), factory.shutdown.clone()))
            .collect();
        let init = graph
            .classes
            .iter()
            .zip(&code.classes)
            .map(|(class, factory)| {
                (
                    class.name.clone(),
                    factory.on_module_init.clone(),
                    factory.on_application_bootstrap.clone(),
                )
            })
            .collect();
        Ok(Container {
            plan,
            instances,
            shutdown,
            init,
        })
    }

    /// `app.init()`: `onModuleInit`, then `onApplicationBootstrap`, group by group, and
    /// then (whether they threw or not, as the installed release does:
    /// [`Container::initialize`]) the lines `bufferLogs` kept. An error is what
    /// Nest would print before exiting. Nest's own lines around the hooks
    /// (`RoutesResolver`'s with controllers, `Nest application successfully started`
    /// after them) go to the application's own logger, if set; Nest's `ConsoleLogger`
    /// prints them, the binary does not, but they count for the next timestamped line.
    pub fn init(&self) -> Result<(), String> {
        self.initialize(None).map_err(|failed| match failed {
            InitError::Hook(message) => message,
            InitError::Logger(thrown) => {
                format!("the application's logger threw {}", thrown.report())
            }
        })
    }

    /// [`Container::init`], with what failed: a hook (Nest's message), or the
    /// application's own logger (what it threw, which `init()` rejects with). `ready` runs
    /// when the hooks are done, before any other event: gateways take clients from then on.
    pub fn initialize(&self, ready: Option<fn()>) -> Result<(), InitError> {
        let controllers = self
            .plan
            .instances
            .iter()
            .any(|p| p.role == Role::Controller);
        let result = crate::log::nest_routes(controllers)
            .map_err(InitError::Logger)
            .and_then(|()| self.call_init_hooks(ready).map_err(InitError::Hook))
            .and_then(|()| crate::log::nest_ready().map_err(InitError::Logger));
        // `finally { this.flushLogsIfAutoFlushEnabled() }`: a throw there replaces the
        // outcome. Before @nestjs/core 12.1.3 only a successful `init()` flushes (at its
        // end), and before 12.1.1 none does: the server's `listen()` callback flushes
        // (`boot::listen`, `server::serve`).
        let releases = crate::releases::get();
        if releases.flush_on_init_failure || (releases.listen_flush && result.is_ok()) {
            crate::log::flush().map_err(InitError::Logger)?;
        }
        result
    }

    /// `init()` of a standalone application context (`createApplicationContext()`
    /// calls it): `onModuleInit`, then `onApplicationBootstrap`, group by group, with
    /// none of the HTTP application's lines around them. Only a failed `init()` flushes
    /// the lines `bufferLogs` kept (from @nestjs/core 12.1.3; before, never): a
    /// successful one leaves them to `app.useLogger()` or `app.flushLogs()`.
    pub fn initialize_context(&self) -> Result<(), InitError> {
        let result = self.call_init_hooks(None).map_err(InitError::Hook);
        if result.is_err() && crate::releases::get().flush_on_init_failure {
            crate::log::flush().map_err(InitError::Logger)?;
        }
        result
    }

    /// `ready` runs once every hook is done, maybe twice.
    fn call_init_hooks(&self, ready: Option<fn()>) -> Result<(), String> {
        let mut realm = Some(realm::enter());
        let plan = &self.plan;
        type HookOf = fn(&(String, Option<Hook>, Option<Hook>)) -> Option<&Hook>;
        let hooks: [(&str, HookOf); 2] = [
            ("onModuleInit", |class| class.1.as_ref()),
            ("onApplicationBootstrap", |class| class.2.as_ref()),
        ];
        let has_hook = |group: &Vec<usize>, hook_of: HookOf| {
            group.iter().any(|&i| {
                plan.instances[i]
                    .class()
                    .is_some_and(|class| hook_of(&self.init[class]).is_some())
            })
        };
        let mut groups: Vec<(&str, HookOf, &Vec<usize>)> = Vec::new();
        for (name, hook_of) in hooks {
            let own = plan
                .hook_groups
                .iter()
                .filter(|group| has_hook(group, hook_of));
            groups.extend(own.map(|group| (name, hook_of, group)));
        }
        let last = groups.len().saturating_sub(1);
        for (at, (name, hook_of, group)) in groups.into_iter().enumerate() {
            // `await Promise.all(group.map(async (i) => i.hook()))`: every hook of
            // the group starts before any of them continues after an `await`.
            let mut called = Vec::new();
            for &i in group {
                let (Some(class), Injected::Object { instance, .. }) =
                    (plan.instances[i].class(), &self.instances[i])
                else {
                    continue;
                };
                if let Some(hook) = hook_of(&self.init[class]) {
                    called.push((class, hook(instance)));
                }
            }
            // The next group is called in the same turn, unless a hook waits for something:
            // a rejection that nothing handles is reported when the turn ends.
            js::promise::run_jobs();
            if let Some(ready) = ready.filter(|_| at == last) {
                // In the turn in which the last one settles: this thread is woken
                // later, when a client may have come.
                when_fulfilled(called.iter().map(|(_, outcome)| outcome), ready);
                js::promise::run_jobs();
            }
            for (class, outcome) in called {
                let settled = match outcome {
                    Ok(Value::Promise(promise)) => {
                        if promise.result().is_none() {
                            js::run_microtasks();
                        }
                        crate::io::wait(&promise, &mut realm);
                        promise.result().unwrap_or_else(|| {
                            Err(Thrown::unsupported("a hook that never settles".to_owned()))
                        })
                    }
                    other => other,
                };
                settled.map_err(|thrown| {
                    format!("{}.{name}() threw {}", self.init[class].0, thrown.report())
                })?;
            }
        }
        if let Some(ready) = ready {
            ready();
        }
        Ok(())
    }

    /// What `app.get(token)` returns for the provider of `class` in `module`.
    pub fn provided(&self, module: usize, class: usize) -> Injected {
        self.made(module, &Make::Class(class))
    }

    /// What `app.get(token)` returns for the provider of `module` that `make` makes
    /// (a `useValue` value, a `useFactory` factory's result).
    pub fn made(&self, module: usize, make: &Make) -> Injected {
        let index = self
            .plan
            .instances
            .iter()
            .position(|p| p.module == module && p.make == *make && p.role == Role::Provider)
            .expect("the build resolves `app.get()` to a planned provider");
        self.instances[index].clone()
    }

    /// One step of Nest's shutdown (`app.close()`, or a signal after
    /// `enableShutdownHooks()`): the phase's hook of every instance that has one, group
    /// by group ([`Plan::shutdown_groups`]). Every hook of a group is called before any
    /// of them resumes after an `await`, and their results are awaited together with
    /// `Promise.allSettled`: a hook that throws or rejects is logged (Nest's
    /// `Logger.error`) and the shutdown goes on. `signal` is the signal's name (`None`:
    /// `app.close()`, whose hooks get `undefined`).
    pub fn shutdown_hooks(&self, phase: ShutdownPhase, signal: Option<&str>) {
        let signal = || signal.map_or(Value::Undefined, Value::str);
        let mut realm = Some(realm::enter());
        for group in &self.plan.shutdown_groups {
            let mut called = Vec::new();
            for &i in group {
                let (Some(class), Injected::Object { instance, .. }) =
                    (self.plan.instances[i].class(), &self.instances[i])
                else {
                    continue;
                };
                let hooks = &self.shutdown[class].1;
                let outcome = match phase {
                    ShutdownPhase::Destroy => {
                        hooks.on_module_destroy.as_ref().map(|hook| hook(instance))
                    }
                    ShutdownPhase::BeforeShutdown => hooks
                        .before_application_shutdown
                        .as_ref()
                        .map(|hook| hook(instance, signal())),
                    ShutdownPhase::Shutdown => hooks
                        .on_application_shutdown
                        .as_ref()
                        .map(|hook| hook(instance, signal())),
                };
                if let Some(outcome) = outcome {
                    called.push((class, outcome));
                }
            }
            js::run_microtasks();
            for (class, outcome) in called {
                let settled = match outcome {
                    Ok(Value::Promise(promise)) => {
                        crate::io::wait(&promise, &mut realm);
                        promise.result().unwrap_or_else(|| {
                            Err(Thrown::unsupported("a hook that never settles".to_owned()))
                        })
                    }
                    other => other,
                };
                if let Err(thrown) = settled {
                    hook_failed(&self.shutdown[class].0, phase, thrown);
                }
            }
        }
    }

    /// The instance of controller `class` in `module`.
    pub fn controller<T: Any + Send + Sync>(&self, module: usize, class: usize) -> Arc<T> {
        self.instance(module, class, Role::Controller)
    }

    /// The instance of provider class `class` in `module`.
    pub fn provider<T: Any + Send + Sync>(&self, module: usize, class: usize) -> Arc<T> {
        self.instance(module, class, Role::Provider)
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
            .position(|p| p.module == module && p.make == Make::Class(class) && p.role == role)
            .expect("every class of a scanned module is planned");
        let Injected::Object { instance, .. } = &self.instances[index] else {
            unreachable!("a class is planned as an instance");
        };
        Arc::clone(instance)
            .downcast::<T>()
            .expect("the generated code asks for the class's own type")
    }
}

/// The factory of a class that is only a token (a package's `EventEmitter2`): no
/// provider creates it under its own name.
pub fn token_only(_: &[Injected]) -> Result<Instance, Thrown> {
    unreachable!("the container never creates a class that is only a token")
}

/// What code running in a class's constructor does with the instance once the
/// container has it ([`when_constructed`]).
type Constructed = Box<dyn FnOnce(&Injected) + Send>;

static CONSTRUCTED: std::sync::Mutex<Vec<Constructed>> = std::sync::Mutex::new(Vec::new());

/// Runs `then` with the instance whose constructor is running, as the container hands
/// it out (with its methods by name), right after the constructor returns; never when
/// it throws. A package's base class that keeps `this` (passport's `passport.use(name,
/// this)` in a strategy's `super()`) does its work through this. Constructors run one
/// at a time: the container creates the dependencies first.
pub fn when_constructed(then: impl FnOnce(&Injected) + Send + 'static) {
    CONSTRUCTED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .push(Box::new(then));
}

fn take_constructed() -> Vec<Constructed> {
    std::mem::take(
        &mut *CONSTRUCTED
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner),
    )
}

/// `(class, instance, is a controller)` in [`Plan::discovery`] order.
type Discovered = Vec<(usize, Injected, bool)>;

static DISCOVERED: std::sync::Mutex<Discovered> = std::sync::Mutex::new(Vec::new());

fn set_discovered(found: Discovered) {
    *DISCOVERED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = found;
}

/// `DiscoveryService`: every class instance of the application that is being created,
/// as `(class, instance)` in [`Plan::discovery`] order. Lifecycle hooks may call it
/// (the container sets it before `onModuleInit`).
pub fn discovered() -> Vec<(usize, Injected)> {
    DISCOVERED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .iter()
        .map(|(class, injected, _)| (*class, injected.clone()))
        .collect()
}

/// [`discovered`] as `[...getControllers(), ...getProviders()]` lists them (what
/// @nestjs/schedule's explorer walks): the controllers first, each part in its order.
pub fn discovered_controllers_first() -> Vec<(usize, Injected)> {
    let all = DISCOVERED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone();
    let (controllers, providers): (Vec<_>, Vec<_>) =
        all.into_iter().partition(|(_, _, controller)| *controller);
    controllers
        .into_iter()
        .chain(providers)
        .map(|(class, injected, _)| (class, injected))
        .collect()
}

/// Dependency `index`, as the class it was planned to be.
pub fn dep<T: Any + Send + Sync>(deps: &[Injected], index: usize) -> Arc<T> {
    match &deps[index] {
        Injected::Object { instance, .. } => Arc::clone(instance)
            .downcast::<T>()
            .expect("the container passes the planned dependency"),
        Injected::Value(_) => {
            unreachable!("the build checks that a class dependency is an instance")
        }
    }
}

/// Dependency `index` as a JavaScript value (`useValue`, `useFactory`, or `undefined`).
pub fn value(deps: &[Injected], index: usize) -> Value {
    match &deps[index] {
        Injected::Value(value) => value.clone(),
        Injected::Object { .. } => {
            unreachable!("the build checks that a value dependency is a value")
        }
    }
}

/// `this.dependency.method(...args)` through a token whose provider may be another class
/// than the parameter's type, or `undefined`. `callee` is the source text of
/// `this.dependency.method`, for V8's message.
pub fn call(
    target: &Injected,
    method: &str,
    callee: &str,
    mut args: Vec<Value>,
) -> Result<Value, Thrown> {
    if let (Injected::Value(object), Some((writes, field))) = (target, field_of(method)) {
        if !writes {
            return js::get(object, field);
        }
        let value = args.pop().unwrap_or(Value::Undefined);
        js::set(object, field, value.clone())?;
        return Ok(value);
    }
    match target {
        Injected::Object { instance, dispatch } => dispatch
            .as_ref()
            .and_then(|dispatch| dispatch(instance, method, args))
            .unwrap_or_else(|| match field_of(method) {
                Some((_, field)) => Err(Thrown::unsupported(format!(
                    "`{field}` of a provider whose class does not declare it"
                ))),
                None => Err(TypeError(format!("{callee} is not a function")).into()),
            }),
        Injected::Value(Value::Undefined) => Err(TypeError(format!(
            "Cannot read properties of undefined (reading '{method}')"
        ))
        .into()),
        Injected::Value(Value::Null) => Err(TypeError(format!(
            "Cannot read properties of null (reading '{method}')"
        ))
        .into()),
        Injected::Value(_) => Err(TypeError(format!("{callee} is not a function")).into()),
    }
}

/// The field that a method the frontend made for `this.service.field` reads, or writes
/// (`true`).
fn field_of(method: &str) -> Option<(bool, &str)> {
    let read = method
        .strip_prefix("#field.get_")
        .map(|field| (false, field));
    read.or_else(|| {
        method
            .strip_prefix("#field.set_")
            .map(|field| (true, field))
    })
}

/// `value.method(args)` by name on a value: the instance a factory's parameter holds
/// ([`Object::injected`]), or any other value, which throws V8's `TypeError`.
pub fn call_value(
    target: &Value,
    method: &str,
    callee: &str,
    args: Vec<Value>,
) -> Result<Value, Thrown> {
    if let Value::Object(object) = target {
        let injected = object.borrow().injected_instance().cloned();
        if let Some(injected) = injected {
            return call(&injected, method, callee, args);
        }
    }
    call(&Injected::Value(target.clone()), method, callee, args)
}

/// Argument `index` of a call by name: `undefined` when the caller passed fewer.
pub fn arg(args: &[Value], index: usize) -> Value {
    args.get(index).cloned().unwrap_or(Value::Undefined)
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
            ClassDef::new("CatsController", vec![Dep::class(0)]),
            ClassDef::new("LoggerService", vec![]),
            ClassDef::new("AuditService", vec![Dep::class(2)]),
        ]
    }

    fn graph(modules: Vec<ModuleDef>) -> Graph {
        Graph {
            classes: classes(),
            modules,
            symbols: Vec::new(),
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
                .class_providers(vec![D(0), D(4)])
                .controllers(vec![D(1)])
                .injectables(vec![4]),
        ]);
        g.classes.push(ClassDef::new(
            "RolesGuard",
            vec![Dep::new(Token::Builtin("Reflector".into())), Dep::class(0)],
        ));
        assert_eq!(
            messages(&g),
            vec![unknown_dependencies(
                &g,
                &Site::Class { class: 4, dep: 1 },
                "AppModule",
                false
            )]
        );
        g.modules[0].enhancers.clear();
        let plan = g.plan().unwrap();
        let planned: Vec<(usize, usize, Role, Vec<Arg>)> = plan
            .instances
            .iter()
            .map(|p| (p.module, p.class().unwrap(), p.role, p.args.clone()))
            .collect();
        let builtin_and_0 = vec![Arg::Builtin, Arg::Instance(0)];
        assert_eq!(
            planned,
            vec![
                (1, 0, Role::Provider, vec![]),
                (1, 4, Role::Provider, builtin_and_0.clone()),
                (1, 4, Role::Injectable, builtin_and_0),
                (1, 1, Role::Controller, vec![Arg::Instance(0)]),
            ]
        );
    }

    #[test]
    fn own_providers_and_exported_providers_of_imports() {
        let g = graph(vec![
            ModuleDef::new("AppModule").imports(vec![D(1)]),
            ModuleDef::new("CatsModule")
                .imports(vec![D(3)])
                .class_providers(vec![D(0), D(3)])
                .controllers(vec![D(1)]),
            ModuleDef::new("SharedModule"),
            ModuleDef::new("LoggerModule")
                .class_providers(vec![D(2)])
                .exports(vec![Entry::Defined(Export::Token(Token::Class(2)))]),
        ]);
        let plan = g.plan().unwrap();
        assert_eq!(plan.modules, vec![0, 1, 3]);
        let planned: Vec<(usize, usize)> = plan
            .instances
            .iter()
            .map(|p| (p.module, p.class().unwrap()))
            .collect();
        // CatsService, then AuditService after its LoggerService (declared in LoggerModule).
        assert_eq!(planned, vec![(1, 0), (3, 2), (1, 3), (1, 1)]);
    }

    #[test]
    fn a_provider_that_is_not_exported_is_not_visible() {
        let g = graph(vec![
            ModuleDef::new("AppModule").imports(vec![D(1)]),
            ModuleDef::new("CatsModule")
                .imports(vec![D(3)])
                .class_providers(vec![D(3)]),
            ModuleDef::new("SharedModule"),
            ModuleDef::new("LoggerModule").class_providers(vec![D(2)]),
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
            .class_providers(vec![D(2)])
            .exports(vec![Entry::Defined(Export::Token(Token::Class(2)))]);
        let reexporting = graph(vec![
            ModuleDef::new("AppModule")
                .imports(vec![D(2)])
                .class_providers(vec![D(3)]),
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
                .class_providers(vec![D(3)]),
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
                .class_providers(vec![D(2), D(2)]),
            ModuleDef::new("CatsModule").class_providers(vec![D(2)]),
            ModuleDef::new("SharedModule").imports(vec![D(1)]),
        ]);
        let plan = g.plan().unwrap();
        assert_eq!(plan.modules, vec![0, 1, 2]);
        assert_eq!(plan.instances.len(), 2, "{plan:?}");
    }

    #[test]
    fn self_injection_and_globals_are_unknown_and_undefined_is_undefined() {
        let mut g = graph(vec![ModuleDef::new("AppModule").class_providers(vec![
            D(0),
            D(2),
            D(3),
        ])]);
        g.classes[0].deps = vec![Dep::class(2), Dep::class(0)];
        g.classes[2].deps = vec![
            Dep::new(Token::Global("Object".into())),
            Dep::new(Token::Global("String".into())),
        ];
        g.classes[3].deps = vec![Dep::new(Token::Undefined)];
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
                .class_providers(vec![D(0), U])
                .exports(vec![
                    Entry::Defined(Export::Token(Token::Class(2))),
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
                .class_providers(vec![D(0)]),
            ModuleDef::new("CatsModule")
                .imports(vec![D(3)])
                .class_providers(vec![D(3)]),
            ModuleDef::new("SharedModule"),
            ModuleDef::new("LoggerModule")
                .class_providers(vec![D(2)])
                .exports(vec![Entry::Defined(Export::Token(Token::Class(2)))]),
        ]);
        assert_eq!(g.distances()[..], [1, 2, 0, 3]);
        let plan = g.plan().unwrap();
        let order: Vec<&str> = plan
            .hook_order
            .iter()
            .map(|&i| g.classes[plan.instances[i].class().unwrap()].name.as_str())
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
            ModuleDef::new("AppModule").class_providers(vec![D(0), D(2)]),
        ]);
        g.classes[0].deps = vec![Dep::class(2)];
        g.classes[2].deps = vec![Dep::class(0)];
        assert_eq!(
            g.plan().unwrap_err(),
            vec![WiringError::Circular {
                token: Token::Class(0)
            }]
        );
    }

    #[test]
    fn the_container_builds_instances_and_runs_hooks_in_order() {
        struct Counter(Field);
        fn counter(_: &[Injected]) -> Result<Instance, Thrown> {
            Ok(Arc::new(Counter(Field::new(Value::Number(0.0)))))
        }
        struct Reader(Arc<Counter>, Field);
        fn reader(deps: &[Injected]) -> Result<Instance, Thrown> {
            Ok(Arc::new(Reader(dep(deps, 0), Field::new(Value::Undefined))))
        }
        let g = Graph {
            classes: vec![
                ClassDef::new("Counter", vec![]),
                ClassDef::new("Reader", vec![Dep::class(0)]),
            ],
            modules: vec![
                ModuleDef::new("AppModule")
                    .class_providers(vec![D(0)])
                    .controllers(vec![D(1)]),
            ],
            symbols: Vec::new(),
        };
        let container = Container::start(
            &g,
            Code::classes(vec![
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
            ]),
        )
        .unwrap();
        let reader: Arc<Reader> = container.controller(0, 1);
        assert!(reader.1.get().strict_equals(&Value::Number(41.0)));
        assert!(reader.0.0.get().strict_equals(&Value::Number(42.0)));
    }

    #[test]
    fn shutdown_hooks_run_in_nests_order_and_survive_a_throw() {
        // Nest's `callDestroyHook`/`callBeforeShutdownHook`/`callShutdownHook`: the
        // modules in reverse of the init order (the root module first), each module's
        // instances by hierarchy level descending (a controller before the service it
        // injects); a hook that throws is logged and the others still run.
        thread_local! {
            static LOG: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
        }
        struct Named(&'static str);
        fn log(i: &Instance, what: &str) {
            let name = cast::<Named>(i).0;
            LOG.with(|log| log.borrow_mut().push(format!("{name}.{what}")));
        }
        fn init(i: &Instance) -> Result<Value, Thrown> {
            log(i, "init");
            Ok(Value::Undefined)
        }
        fn destroy(i: &Instance) -> Result<Value, Thrown> {
            log(i, "destroy");
            Ok(Value::Undefined)
        }
        fn before(i: &Instance, signal: Value) -> Result<Value, Thrown> {
            log(i, &format!("before {}", signal.to_js_string().unwrap()));
            Ok(Value::Undefined)
        }
        fn before_throws(i: &Instance, _: Value) -> Result<Value, Thrown> {
            log(i, "before throws");
            Err(crate::js::TypeError("boom".to_owned()).into())
        }
        fn shutdown(i: &Instance, signal: Value) -> Result<Value, Thrown> {
            log(i, &format!("shutdown {}", signal.to_js_string().unwrap()));
            Ok(Value::Undefined)
        }
        fn app_service(_: &[Injected]) -> Result<Instance, Thrown> {
            Ok(Arc::new(Named("AppService")))
        }
        fn cats_service(_: &[Injected]) -> Result<Instance, Thrown> {
            Ok(Arc::new(Named("CatsService")))
        }
        fn cats_controller(_: &[Injected]) -> Result<Instance, Thrown> {
            Ok(Arc::new(Named("CatsController")))
        }
        let g = Graph {
            classes: vec![
                ClassDef::new("AppService", vec![]),
                ClassDef::new("CatsService", vec![]),
                ClassDef::new("CatsController", vec![Dep::class(1)]),
            ],
            modules: vec![
                ModuleDef::new("AppModule")
                    .imports(vec![D(1)])
                    .class_providers(vec![D(0)]),
                ModuleDef::new("CatsModule")
                    .class_providers(vec![D(1)])
                    .controllers(vec![D(2)]),
            ],
            symbols: Vec::new(),
        };
        let hooks = |factory: Factory| {
            factory
                .on_module_init(init)
                .on_module_destroy(destroy)
                .before_application_shutdown(before)
                .on_application_shutdown(shutdown)
        };
        let container = Container::start(
            &g,
            Code::classes(vec![
                hooks(Factory::new(app_service)),
                hooks(Factory::new(cats_service)).before_application_shutdown(before_throws),
                hooks(Factory::new(cats_controller)),
            ]),
        )
        .unwrap();
        for phase in [
            ShutdownPhase::Destroy,
            ShutdownPhase::BeforeShutdown,
            ShutdownPhase::Shutdown,
        ] {
            container.shutdown_hooks(phase, Some("SIGTERM"));
        }
        let log = LOG.with(|log| log.borrow().clone());
        assert_eq!(
            log,
            [
                "CatsService.init",
                "CatsController.init",
                "AppService.init",
                "AppService.destroy",
                "CatsController.destroy",
                "CatsService.destroy",
                "AppService.before SIGTERM",
                "CatsController.before SIGTERM",
                "CatsService.before throws",
                "AppService.shutdown SIGTERM",
                "CatsController.shutdown SIGTERM",
                "CatsService.shutdown SIGTERM",
            ]
        );
    }

    fn token(name: &str) -> Token {
        Token::Name(name.to_owned())
    }

    fn value_provider(name: &str, value: usize) -> Entry<ProviderDef> {
        D(ProviderDef::new(token(name), Provide::Value(value)))
    }

    #[test]
    fn custom_providers_resolve_by_token() {
        // CatsService takes 'CONFIG' (a value), a symbol (a factory of 'CONFIG') and
        // LoggerService, which is `useClass: AuditService` and also aliased as 'LOG'.
        let mut g = graph(vec![ModuleDef::new("AppModule").providers(vec![
            value_provider("CONFIG", 0),
            D(ProviderDef::new(
                Token::Symbol(0),
                Provide::Factory {
                    factory: 0,
                    inject: vec![
                        Dep::new(token("CONFIG")),
                        Dep::new(token("NOPE")).optional(),
                    ],
                },
            )),
            D(ProviderDef::new(Token::Class(2), Provide::Class(3))),
            D(ProviderDef::new(
                token("LOG"),
                Provide::Existing(Token::Class(2)),
            )),
            D(ProviderDef::class(0)),
        ])]);
        g.symbols.push("PREFIX".to_owned());
        g.classes[3].deps = vec![];
        g.classes[0].deps = vec![
            Dep::new(token("CONFIG")),
            Dep::new(Token::Symbol(0)),
            Dep::class(2),
            Dep::new(token("LOG")),
            Dep::new(token("MISSING")).optional(),
        ];
        let plan = g.plan().unwrap();
        let made: Vec<(Make, Vec<Arg>)> = plan
            .instances
            .iter()
            .map(|p| (p.make.clone(), p.args.clone()))
            .collect();
        assert_eq!(
            made,
            vec![
                (Make::Value(0), vec![]),
                (Make::Factory(0), vec![Arg::Instance(0), Arg::Undefined]),
                (Make::Class(3), vec![]),
                (
                    Make::Class(0),
                    vec![
                        Arg::Instance(0),
                        Arg::Instance(1),
                        Arg::Instance(2),
                        Arg::Instance(2),
                        Arg::Undefined
                    ]
                ),
            ]
        );
        // Only class instances have hooks: AuditService (level 1), CatsService (3).
        assert_eq!(plan.hook_groups, vec![vec![2], vec![3]]);
    }

    #[test]
    fn the_last_provider_of_a_token_wins_at_the_first_position() {
        let g = graph(vec![
            ModuleDef::new("AppModule")
                .providers(vec![
                    D(ProviderDef::class(2)),
                    D(ProviderDef::class(0)),
                    value_provider("X", 0),
                    D(ProviderDef::new(Token::Class(2), Provide::Class(3))),
                ])
                .controllers(vec![D(1)]),
        ]);
        let mut g = g;
        g.classes[3].deps = vec![];
        let plan = g.plan().unwrap();
        let made: Vec<Make> = plan.instances.iter().map(|p| p.make.clone()).collect();
        assert_eq!(
            made,
            vec![
                Make::Class(3),
                Make::Class(0),
                Make::Value(0),
                Make::Class(1)
            ]
        );
    }

    #[test]
    fn unknown_tokens_get_nests_messages() {
        let mut g = graph(vec![ModuleDef::new("AppModule").providers(vec![
            D(ProviderDef::class(0)),
            D(ProviderDef::new(
                token("FACTORY"),
                Provide::Factory {
                    factory: 0,
                    inject: vec![Dep::class(0), Dep::new(Token::Symbol(0))],
                },
            )),
            D(ProviderDef::new(
                token("ALIAS"),
                Provide::Existing(token("GONE")),
            )),
            D(ProviderDef::class(2)),
        ])]);
        g.symbols.push("KEY".to_owned());
        g.classes[0].deps = vec![Dep::new(token("CONFIG")), Dep::class(2)];
        g.classes[2].deps = vec![Dep::new(token("X")).property("x")];
        let messages = messages(&g);
        assert_eq!(messages.len(), 4, "{messages:#?}");
        assert!(messages[0].starts_with(
            "Nest can't resolve dependencies of the CatsService (?, LoggerService). Please make sure that the \
             argument \"CONFIG\" at index [0] is available in the AppModule module.\n\nPotential solutions:\n\
             - Is AppModule a valid NestJS module?\n- If \"CONFIG\" is a provider, is it part of the current \
             AppModule?\n"
        ), "{}", messages[0]);
        // LoggerService is resolved for CatsService, so its error comes second.
        assert!(messages[1].starts_with(
            "Nest can't resolve dependencies of the LoggerService. Please make sure that the \"x\" property is \
             available in the current context.\n\nPotential solutions:\n- Is AppModule a valid NestJS module?\n\
             - If \"X\" is a provider,"
        ), "{}", messages[1]);
        assert!(messages[2].starts_with(
            "Nest can't resolve dependencies of the FACTORY (CatsService, ?). Please make sure that the argument \
             Symbol(KEY) at index [1] is available in the AppModule module."
        ), "{}", messages[2]);
        assert!(messages[3].starts_with(
            "Nest can't resolve dependencies of the ALIAS (?). Please make sure that the argument \"GONE\" at \
             index [0] is available in the AppModule module."
        ), "{}", messages[3]);
    }

    #[test]
    fn a_provider_cannot_inject_its_own_token_unless_optional() {
        let mut g =
            graph(vec![ModuleDef::new("AppModule").providers(vec![D(
                ProviderDef::new(token("A"), Provide::Class(0)),
            )])]);
        g.classes[0].deps = vec![Dep::new(token("A"))];
        assert!(messages(&g)[0].contains("argument \"A\" at index [0] is available"));
        g.classes[0].deps = vec![Dep::new(token("A")).optional()];
        assert_eq!(g.plan().unwrap().instances[0].args, vec![Arg::Undefined]);
    }

    /// R11: from @nestjs/core 12.4.1 a provider's hierarchy level counts its `@Inject()`
    /// properties; before, a provider whose only dependency is a property sits on level
    /// 1 and its hooks run before its dependency's.
    #[test]
    fn hierarchy_levels_count_properties_from_core_12_4_1() {
        let g = Graph {
            classes: vec![
                ClassDef::new("ByProperty", vec![Dep::class(1).property("leaf")]),
                ClassDef::new("Leaf", vec![]),
                ClassDef::new("ByCtor", vec![Dep::class(0)]),
            ],
            modules: vec![ModuleDef::new("AppModule").class_providers(vec![D(0), D(1), D(2)])],
            symbols: Vec::new(),
        };
        let order = || {
            let plan = g.plan().unwrap();
            plan.hook_order
                .iter()
                .map(|&i| g.classes[plan.instances[i].class().unwrap()].name.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(order(), ["Leaf", "ByProperty", "ByCtor"]);
        let before = crate::releases::Releases {
            property_hierarchy: false,
            ..crate::releases::Releases::LATEST
        };
        assert_eq!(
            crate::releases::with(before, order),
            ["ByProperty", "Leaf", "ByCtor"]
        );
    }

    #[test]
    fn global_modules_are_visible_everywhere_and_initialize_first() {
        // AppModule imports CatsModule; ConfigModule is global and imported only by
        // AppModule; CatsModule's AuditService gets its LoggerService from it.
        let g = graph(vec![
            ModuleDef::new("AppModule")
                .imports(vec![D(1), D(3)])
                .class_providers(vec![D(0)]),
            ModuleDef::new("CatsModule").class_providers(vec![D(3)]),
            ModuleDef::new("SharedModule"),
            ModuleDef::new("ConfigModule")
                .global(true)
                .class_providers(vec![D(2)])
                .exports(vec![D(Export::Token(Token::Class(2)))]),
        ]);
        let plan = g.plan().unwrap();
        let order: Vec<&str> = plan
            .hook_order
            .iter()
            .map(|&i| g.classes[plan.instances[i].class().unwrap()].name.as_str())
            .collect();
        assert_eq!(order, ["LoggerService", "AuditService", "CatsService"]);
        let mut local = g.clone();
        local.modules[3].global = false;
        assert!(
            messages(&local)[0]
                .contains("argument LoggerService at index [0] is available in the CatsModule")
        );
    }

    #[test]
    fn dynamic_modules_are_modules_of_their_own() {
        // AppModule imports UsersModule and OrdersModule; each imports its own
        // IdModule.register() (modules 3 and 4, both of class IdModule), which provides
        // 'OPTIONS' and exports LoggerService. Module 4 also imports SharedModule (2)
        // through its dynamic metadata and re-exports IdModule by class.
        let mut g = graph(vec![
            ModuleDef::new("AppModule").imports(vec![D(1), D(5)]),
            ModuleDef::new("UsersModule")
                .imports(vec![D(3)])
                .class_providers(vec![D(3)]),
            ModuleDef::new("SharedModule"),
            ModuleDef::new("IdModule")
                .providers(vec![value_provider("OPTIONS", 0), D(ProviderDef::class(2))])
                .exports(vec![D(Export::Token(Token::Class(2)))]),
            ModuleDef::new("IdModule")
                .imports(vec![D(2)])
                .dynamic_imports(1)
                .providers(vec![value_provider("OPTIONS", 1), D(ProviderDef::class(2))])
                .exports(vec![D(Export::Token(Token::Class(2)))]),
            // Re-exports IdModule by its class, which module 3 stands for as well.
            ModuleDef::new("OrdersModule")
                .imports(vec![D(4)])
                .class_providers(vec![D(3)])
                .exports(vec![D(Export::Module(3))]),
        ]);
        g.classes[2].deps = vec![Dep::new(token("OPTIONS"))];
        let plan = g.plan().unwrap();
        // Module 4 brings SharedModule (2) into the container with it.
        assert_eq!(plan.modules, vec![0, 1, 3, 5, 4, 2]);
        let made: Vec<(usize, Make, Vec<Arg>)> = plan
            .instances
            .iter()
            .map(|p| (p.module, p.make.clone(), p.args.clone()))
            .collect();
        assert_eq!(
            made,
            vec![
                (3, Make::Value(0), vec![]),
                (3, Make::Class(2), vec![Arg::Instance(0)]),
                (1, Make::Class(3), vec![Arg::Instance(1)]),
                (4, Make::Value(1), vec![]),
                (4, Make::Class(2), vec![Arg::Instance(3)]),
                (5, Make::Class(3), vec![Arg::Instance(4)]),
            ]
        );
        // An export of a module class that the module does not import.
        g.modules[1].exports = vec![D(Export::Module(5))];
        assert!(messages(&g)[0].contains("the exported OrdersModule is available"));
    }

    #[test]
    fn the_container_makes_values_factories_and_dispatches_by_name() {
        struct Logger;
        fn logger(_: &[Injected]) -> Result<Instance, Thrown> {
            Ok(Arc::new(Logger))
        }
        fn dispatch(_: &Instance, method: &str, args: Vec<Value>) -> Option<Result<Value, Thrown>> {
            (method == "log").then(|| Ok(arg(&args, 1)))
        }
        struct Cats(Value, Injected);
        fn cats(deps: &[Injected]) -> Result<Instance, Thrown> {
            Ok(Arc::new(Cats(value(deps, 0), deps[1].clone())))
        }
        let g = Graph {
            classes: vec![
                ClassDef::new("Logger", vec![]),
                ClassDef::new(
                    "Cats",
                    vec![Dep::new(token("PREFIX")), Dep::new(token("LOGGER"))],
                ),
            ],
            modules: vec![
                ModuleDef::new("AppModule")
                    .providers(vec![
                        value_provider("CONFIG", 0),
                        D(ProviderDef::new(
                            token("PREFIX"),
                            Provide::Factory {
                                factory: 0,
                                inject: vec![Dep::new(token("CONFIG"))],
                            },
                        )),
                        D(ProviderDef::new(token("LOGGER"), Provide::Class(0))),
                    ])
                    .controllers(vec![D(1)]),
            ],
            symbols: Vec::new(),
        };
        let code = Code {
            classes: vec![Factory::new(logger).dispatch(dispatch), Factory::new(cats)],
            values: vec![Box::new(|| {
                Ok(Value::object(vec![("prefix", Value::from("cat"))]))
            })],
            factories: vec![Box::new(|args: Vec<Value>| {
                let config = args[0].clone();
                // An async factory: `async (config) => config.prefix`.
                Ok(js::async_fn(async move { js::get(&config, "prefix") }))
            })],
        };
        let container = Container::start(&g, code).unwrap();
        let cats: Arc<Cats> = container.controller(0, 1);
        assert!(cats.0.strict_equals(&Value::from("cat")));
        let logged = call(
            &cats.1,
            "log",
            "this.logger.log",
            vec![Value::Null, Value::from("x")],
        );
        assert!(logged.unwrap().strict_equals(&Value::from("x")));
        let error = |result: Result<Value, Thrown>| match result {
            Err(Thrown::Error(message)) => message.text().to_owned(),
            other => panic!("{other:?}"),
        };
        let missing = call(&cats.1, "warn", "this.logger.warn", vec![]);
        assert_eq!(
            error(missing),
            "TypeError: this.logger.warn is not a function"
        );
        let undefined = call(
            &Injected::Value(Value::Undefined),
            "log",
            "this.x.log",
            vec![],
        );
        assert_eq!(
            error(undefined),
            "TypeError: Cannot read properties of undefined (reading 'log')"
        );
    }
}
