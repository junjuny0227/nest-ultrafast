//! Supported packages, one module each: what a package's module, decorators and
//! services mean to the build, behind one small registry ([`PACKAGES`]).
//!
//! The frontend's package modules (`frontend/lib/packages/`) recognize a package's
//! exports by import specifier, check the installed version and the call's options,
//! and record them in the IR ([`ir::PackageModule`]). Here, each package decides what
//! its modules contribute to the generated program; the runtime's package modules
//! (`nest_ultrafast_runtime::packages`) do it at run time. The rest of the translator
//! only asks the registry: no other file names a package. See
//! `docs/architecture.md#packages`.
//!
//! What a package can contribute:
//!
//! - [`Package::check`]: build errors about a module call that need the whole program
//!   (the global prefix, path syntax), located at the call;
//! - [`Package::on_module_init`]: the middleware its module mounts in `onModuleInit`
//!   (Rust code for [`nest_ultrafast_runtime::middleware::Layer`]s), which the
//!   generated `App` gets in Nest's hook order;
//! - [`Package::module`]: what its module provides and exports to the container
//!   (`CACHE_MANAGER`, `EventEmitter2`), and whether it is global, with the classes
//!   that make those providers ([`PackageClass`]: a Rust `di::Factory` each);
//! - [`Package::classes`]: classes of the package that the application names: tokens
//!   (`EventEmitter2` as a parameter type) and enhancer classes (`CacheInterceptor`);
//! - [`Package::enhancer`]: the Rust code of a `pipeline::Interceptor` (or guard, pipe)
//!   made from the container's instance of such an enhancer class;
//! - [`Package::items`]: Rust items the package's factories use, built from the whole
//!   program (the listeners of `@OnEvent()` methods).
//!
//! For engine mode the same package module describes the same things as data of the
//! lowered program, in the shapes of `nest_ultrafast_lir::packages`: a class's
//! [`PackageClass::engine`] factory data, [`Package::layers`] for what `onModuleInit`
//! mounts and [`Package::data`] for what the whole program contributes. The engine's
//! package module of the same specifier (`nest_ultrafast_engine::packages`) turns them
//! into the runtime's factories, layers and enhancers.
//!
//! A package module is a module of the container like any other (it takes part in the
//! scan, the module order and the hook order). Its classes are classes of the graph
//! after the application's own, so the container resolves, orders and reports them
//! with Nest's rules (`Nest can't resolve dependencies of the CacheInterceptor (?, Reflector)`).

mod cache_manager;
mod event_emitter;
mod serve_static;

use crate::{
    ir::{Enhancer, EnhancerKind, PackageModule, Program, Token},
    wiring::Diagnostic,
};

/// The diagnostic code of a package API the build does not support
/// (docs/diagnostics.md). The frontend reports most of them; these need the IR.
pub const PACKAGE_CODE: &str = "NU0010";

/// A class a package contributes to the container.
#[derive(Clone, Debug)]
pub struct PackageClass {
    /// Unique in the package: the export's name for a class of the whole package
    /// (`EventEmitter2`, `CacheInterceptor`), `<module id>:<name>` for a class of one
    /// module call.
    pub key: String,
    /// The class name Nest's messages show.
    pub name: String,
    /// Its constructor parameters.
    pub deps: Vec<PackageDep>,
    /// A Rust expression of type `di::Factory`; `None` for a class that is only a
    /// token (no provider creates it under its own name).
    pub factory: Option<String>,
    /// The same factory as engine data ([`nest_ultrafast_lir::PackageClass::factory`]):
    /// `None` exactly when `factory` is.
    pub engine: Option<serde_json::Value>,
}

#[derive(Clone, Debug)]
pub struct PackageDep {
    pub token: PackageToken,
    pub optional: bool,
}

/// A token in what a package declares.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PackageToken {
    /// A class of the same package, by [`PackageClass::key`].
    Class(String),
    /// A string token (`CACHE_MANAGER`).
    Name(String),
    /// A provider of Nest's core module (`Reflector`).
    Builtin(String),
}

/// How a package's provider makes what it provides.
#[derive(Clone, Debug)]
pub enum Provided {
    /// An instance of a class of the package, by key.
    Class(String),
    /// What another token resolves to (`useExisting`).
    Existing(PackageToken),
}

/// What one module call of a package is to the container.
#[derive(Clone, Debug, Default)]
pub struct ModuleShape {
    pub global: bool,
    /// The classes of this call (keys prefixed with the module's id).
    pub classes: Vec<PackageClass>,
    /// The `providers` array, in order.
    pub providers: Vec<(PackageToken, Provided)>,
    pub exports: Vec<PackageToken>,
}

/// What the build knows about one package.
pub trait Package: Sync {
    /// The import specifier: `@nestjs/serve-static`.
    fn specifier(&self) -> &'static str;

    /// The installed versions whose behavior this support reproduces. Any other
    /// version fails the build (the frontend reports it where the package is used).
    fn versions(&self) -> &'static [&'static str];

    /// Problems with one module call that the frontend could not see.
    fn check(&self, module: &PackageModule, program: &Program) -> Vec<String>;

    /// A Rust expression of type `Vec<Box<dyn Layer>>`: the middleware the module's
    /// `onModuleInit` mounts, or `None` when it mounts none.
    fn on_module_init(
        &self,
        module: &PackageModule,
        program: &Program,
    ) -> Result<Option<String>, String>;

    /// [`Package::on_module_init`] as engine data
    /// ([`nest_ultrafast_lir::PackageLayers::config`]). `Err` is a located `NU0011`: what
    /// the engine cannot mount.
    fn layers(
        &self,
        module: &PackageModule,
        program: &Program,
    ) -> Result<Option<serde_json::Value>, String>;

    /// What the engine's package needs from the whole program
    /// ([`nest_ultrafast_lir::Package::data`]), like [`Package::items`] for the native
    /// backend. `class_index` gives the graph index of a class of the application.
    fn data(
        &self,
        _program: &Program,
        _class_index: &dyn Fn(&str) -> Option<usize>,
    ) -> Result<serde_json::Value, String> {
        Ok(serde_json::Value::Null)
    }

    /// The providers, exports and globality of one module call (whose module id is
    /// `id`), with the classes that make its providers.
    fn module(&self, _module: &PackageModule, _id: &str) -> Result<ModuleShape, String> {
        Ok(ModuleShape::default())
    }

    /// The classes of the whole package: tokens and enhancer classes the application
    /// names by export.
    fn classes(&self) -> Vec<PackageClass> {
        Vec::new()
    }

    /// A Rust expression of type `pipeline::Interceptor` (or `Guard`, `Pipe`) for the
    /// enhancer class `name`; `instance(rust_type)` is the expression of the
    /// container's instance of it, as that Rust type.
    fn enhancer(
        &self,
        name: &str,
        _kind: EnhancerKind,
        _instance: &dyn Fn(&str) -> String,
    ) -> Result<String, String> {
        Err(format!("`{name}` of {} is no enhancer", self.specifier()))
    }

    /// Rust items (statics, functions) the package's factories use. `class_index`
    /// gives the graph index of a class of the application, by IR id.
    fn items(
        &self,
        _program: &Program,
        _class_index: &dyn Fn(&str) -> Option<usize>,
    ) -> Result<String, String> {
        Ok(String::new())
    }
}

/// Every supported package.
pub static PACKAGES: &[&dyn Package] = &[
    &serve_static::ServeStatic,
    &cache_manager::CacheManager,
    &event_emitter::EventEmitter,
];

/// The packages the program uses (a module call, a token, an enhancer or a
/// decorator), in registry order.
pub fn used(program: &Program) -> Vec<&'static dyn Package> {
    let mut specifiers: Vec<String> = Vec::new();
    let token = |token: &Token, out: &mut Vec<String>| {
        if let Token::Package { specifier, .. } = token {
            out.push(specifier.clone());
        }
    };
    let enhancers = |list: &[&Enhancer], out: &mut Vec<String>| {
        for enhancer in list {
            if let Enhancer::Package { specifier, .. } = enhancer {
                out.push(specifier.clone());
            }
        }
    };
    let mut all: Vec<&Enhancer> = Vec::new();
    for module in &program.modules {
        if let Some(call) = &module.package {
            specifiers.push(call.specifier.clone());
        }
        all.extend(module.enhancers.iter().map(|e| &e.enhancer));
        for export in &module.exports {
            token(&export.token, &mut specifiers);
        }
    }
    let classes = program
        .providers
        .iter()
        .map(|p| (&p.deps, &p.methods))
        .chain(program.controllers.iter().map(|c| (&c.deps, &c.methods)));
    for (deps, methods) in classes {
        for dep in deps {
            token(&dep.token, &mut specifiers);
        }
        for method in methods {
            specifiers.extend(method.decorators.iter().map(|d| d.specifier.clone()));
        }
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
        }
    }
    all.extend(program.bootstrap.globals.iter().map(|g| &g.enhancer));
    enhancers(&all, &mut specifiers);
    PACKAGES
        .iter()
        .copied()
        .filter(|package| specifiers.iter().any(|s| s == package.specifier()))
        .collect()
}

/// The support for `specifier`, if there is one.
pub fn lookup(specifier: &str) -> Option<&'static dyn Package> {
    PACKAGES
        .iter()
        .copied()
        .find(|package| package.specifier() == specifier)
}

/// The support of a module call, or why the translator cannot have it.
pub fn support(module: &PackageModule) -> Result<&'static dyn Package, String> {
    let package = lookup(&module.specifier).ok_or_else(|| {
        format!(
            "`{}` is not a package nest-ultrafast supports",
            module.specifier
        )
    })?;
    if !package.versions().contains(&module.version.as_str()) {
        return Err(format!(
            "`{}` {} is installed; nest-ultrafast supports {}",
            module.specifier,
            module.version,
            package.versions().join(", ")
        ));
    }
    Ok(package)
}

/// Every package module call's problems, as located diagnostics.
pub fn check(program: &Program) -> Vec<Diagnostic> {
    let mut diagnostics = Vec::new();
    for module in &program.modules {
        let Some(call) = &module.package else {
            continue;
        };
        let messages = match support(call) {
            Ok(package) => package.check(call, program),
            Err(message) => vec![message],
        };
        diagnostics.extend(messages.into_iter().map(|message| Diagnostic {
            code: PACKAGE_CODE,
            message,
            help: None,
            file: module.source.file.clone(),
            line: module.source.line,
            column: module.source.column,
        }));
    }
    diagnostics
}

/// The Rust expression for what a package module mounts in `onModuleInit`, if any.
pub fn on_module_init(module: &PackageModule, program: &Program) -> Result<Option<String>, String> {
    support(module)?.on_module_init(module, program)
}

/// A Rust string literal.
fn rust_str(text: &str) -> String {
    format!("{text:?}")
}
