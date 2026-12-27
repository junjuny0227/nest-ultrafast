//! Supported packages, one module each: what a package's module, decorators and
//! services mean to the build, behind one small registry ([`PACKAGES`]).
//!
//! The frontend's package modules (`frontend/lib/packages/`) recognize a package's
//! exports by import specifier, check the installed version and the call's options,
//! and record them in the IR ([`ir::PackageModule`]). Here, each package decides what
//! its modules contribute to the lowered program, as data in the shapes of
//! `nest_ultrafast_lir::packages`, and prints that data as Rust for the native backend;
//! the engine's package modules (`nest_ultrafast_engine::packages`) read the same data
//! at startup, and the runtime's (`nest_ultrafast_runtime::packages`) do the work at
//! run time. The rest of the translator only asks the registry: no other file names a
//! package. See `docs/architecture.md#packages`.
//!
//! What a package contributes to the lowering (from the IR):
//!
//! - [`Package::check`]: build errors about a module call that need the whole program
//!   (the global prefix, path syntax), located at the call;
//! - [`Package::module`]: what its module provides and exports to the container
//!   (`CACHE_MANAGER`, `EventEmitter2`), and whether it is global, with the classes
//!   that make those providers ([`PackageClass`]: factory data each);
//! - [`Package::classes`]: classes of the package that the application names: tokens
//!   (`EventEmitter2` as a parameter type) and enhancer classes (`CacheInterceptor`);
//! - [`Package::layers`]: the middleware its module mounts in `onModuleInit`, which
//!   the program gets in Nest's hook order ([`nest_ultrafast_lir::PackageLayers`]);
//! - [`Package::data`]: what it needs from the whole program (the listeners of
//!   `@OnEvent()` methods).
//!
//! What the native backend prints from that data (from the LIR only):
//!
//! - [`Package::rust_factory`]: a class's `di::Factory`;
//! - [`Package::rust_layers`]: the `Vec<Box<dyn Layer>>` of the layers;
//! - [`Package::rust_enhancer`]: the `pipeline::Interceptor` (or guard, pipe) made
//!   from the container's instance of an enhancer class;
//! - [`Package::rust_items`]: Rust items (statics) its factories use;
//! - [`Package::rust_start`]: what it does before the application's code runs.
//!
//! A package module is a module of the container like any other (it takes part in the
//! scan, the module order and the hook order). Its classes are classes of the graph
//! after the application's own, so the container resolves, orders and reports them
//! with Nest's rules (`Nest can't resolve dependencies of the CacheInterceptor (?, Reflector)`).

mod cache_manager;
mod config;
mod event_emitter;
mod jwt;
mod multer;
mod observe;
mod passport;
mod schedule;
pub(crate) mod serve_static;
mod throttler;
mod typeorm;

use crate::{
    ir::{Enhancer, PackageModule, Program, Token},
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
    /// What the package makes the instance from
    /// ([`nest_ultrafast_lir::PackageClass::factory`]); `None` for a class that is only
    /// a token (no provider creates it under its own name).
    pub factory: Option<serde_json::Value>,
}

/// Which list an enhancer is in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Guard,
    Interceptor,
    Pipe,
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

    /// The installed versions whose behavior this support reproduces: the difftested
    /// version up to the next major (0.x: the next minor), as a range `>=a.b.c <x.y.z`
    /// ([`version_matches`], `docs/architecture.md#version-policy`). Any other version
    /// fails the build (the frontend reports it where the package is used).
    fn versions(&self) -> &'static [&'static str];

    /// Problems with one module call that the frontend could not see.
    fn check(&self, module: &PackageModule, program: &Program) -> Vec<String>;

    /// The middleware the module's `onModuleInit` mounts
    /// ([`nest_ultrafast_lir::PackageLayers::config`]), or `None` when it mounts none.
    /// `Err` is a located `NU0011`: what the lowering cannot express.
    fn layers(
        &self,
        module: &PackageModule,
        program: &Program,
    ) -> Result<Option<serde_json::Value>, String>;

    /// What the package needs from the whole program
    /// ([`nest_ultrafast_lir::Package::data`]). `class_index` gives the graph index of a
    /// class of the application, by IR id.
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

    /// Classes the package makes per call in the application (`FileInterceptor('file')`
    /// makes one each): keyed by the IR enhancer's name, with its options as factory data.
    fn program_classes(&self, _program: &Program) -> Result<Vec<PackageClass>, String> {
        Ok(Vec::new())
    }

    /// A Rust expression of type `di::Factory` for the package's class `name`, from its
    /// factory data and the package's [`nest_ultrafast_lir::Package::data`].
    fn rust_factory(
        &self,
        name: &str,
        factory: &serde_json::Value,
        data: &serde_json::Value,
    ) -> Result<String, String>;

    /// A Rust expression of type `Result<(), String>` for what the package does when
    /// the application's code is loaded, before anything else runs
    /// (`ConfigModule.forRoot()` reads its env files then), from its
    /// [`nest_ultrafast_lir::Package::data`]; `None` when it does nothing then.
    fn rust_start(&self, _data: &serde_json::Value) -> Result<Option<String>, String> {
        Ok(None)
    }

    /// A Rust expression of type `Vec<Box<dyn Layer>>` for [`Package::layers`]' data.
    fn rust_layers(&self, _config: &serde_json::Value) -> Result<String, String> {
        Err(format!("{} mounts no middleware", self.specifier()))
    }

    /// A Rust expression of type `pipeline::Interceptor` (or `Guard`, `Pipe`) for the
    /// enhancer class `name`; `instance(rust_type)` is the expression of the
    /// container's instance of it, as that Rust type.
    fn rust_enhancer(
        &self,
        name: &str,
        _kind: Kind,
        _instance: &dyn Fn(&str) -> String,
    ) -> Result<String, String> {
        Err(format!("`{name}` of {} is no enhancer", self.specifier()))
    }

    /// Rust items (statics, functions) the package's factories use, from its
    /// [`nest_ultrafast_lir::Package::data`].
    fn rust_items(&self, _data: &serde_json::Value) -> Result<String, String> {
        Ok(String::new())
    }
}

/// Every supported package.
pub static PACKAGES: &[&dyn Package] = &[
    &serve_static::ServeStatic,
    &cache_manager::CacheManager,
    &event_emitter::EventEmitter,
    &observe::Observe,
    &config::Config,
    &jwt::Jwt,
    &passport::Passport,
    &typeorm::TypeOrm,
    &multer::Multer,
    &schedule::Schedule,
    &throttler::Throttler,
];

/// The enhancers of package `specifier` that carry a call's options (classes made per
/// call), in the order the program lists them: `(name, options)`, each name once.
pub fn enhancers_made<'a>(
    program: &'a Program,
    specifier: &str,
) -> Vec<(&'a str, &'a serde_json::Value)> {
    let mut out: Vec<(&'a str, &'a serde_json::Value)> = Vec::new();
    let mut push = |list: &'a [Enhancer]| {
        for enhancer in list {
            if let Enhancer::Package {
                specifier: s,
                name,
                options: Some(options),
            } = enhancer
                && s == specifier
                && !out.iter().any(|(n, _)| n == name)
            {
                out.push((name, options));
            }
        }
    };
    for gateway in program.providers.iter().filter_map(|p| p.gateway.as_ref()) {
        for enhancer in gateway.enhancers() {
            push(std::slice::from_ref(enhancer));
        }
    }
    for controller in &program.controllers {
        push(&controller.guards);
        push(&controller.interceptors);
        push(&controller.pipes);
        for route in &controller.routes {
            push(&route.guards);
            push(&route.interceptors);
            push(&route.pipes);
            for param in &route.params {
                push(&param.pipes);
            }
        }
    }
    for module in &program.modules {
        for enhancer in &module.enhancers {
            push(std::slice::from_ref(&enhancer.enhancer));
        }
    }
    for global in &program.bootstrap.globals {
        push(std::slice::from_ref(&global.enhancer));
    }
    out
}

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
    for gateway in program.providers.iter().filter_map(|p| p.gateway.as_ref()) {
        all.extend(gateway.enhancers());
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
    if !package
        .versions()
        .iter()
        .any(|spec| version_matches(spec, &module.version))
    {
        return Err(format!(
            "`{}` {} is installed; nest-ultrafast supports {}",
            module.specifier,
            module.version,
            package.versions().join(", ")
        ));
    }
    Ok(package)
}

/// Whether the installed `version` is `spec`: for an exact spec (`1.54.0`) that version,
/// for a range `>=a.b.c <x.y.z` a release (no prerelease tag) from `a.b.c` up to, not
/// including, `x.y.z`. A prerelease is never in a range, and is an exact spec's version
/// only when the spec names it; build metadata (`+build.5`) is ignored, as semver
/// orders versions. `frontend/lib/versions.mjs` reads the same specs the same way
/// (tests/versions.rs compares the two).
pub fn version_matches(spec: &str, version: &str) -> bool {
    let Some(at) = parse_version(version) else {
        return false;
    };
    if let Some(range) = spec.strip_prefix(">=") {
        return parse_range(range).is_some_and(|(low, high)| {
            at.prerelease.is_none() && low <= at.release && at.release < high
        });
    }
    parse_version(spec)
        .is_some_and(|exact| exact.release == at.release && exact.prerelease == at.prerelease)
}

/// `major.minor.patch`
type Release = (u64, u64, u64);

/// A semver version: `major.minor.patch`, an optional `-prerelease` and `+build`.
struct Version<'a> {
    release: Release,
    prerelease: Option<&'a str>,
    build: bool,
}

fn parse_version(text: &str) -> Option<Version<'_>> {
    let identifiers = |part: &str| {
        part.split('.')
            .all(|id| !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'))
    };
    let (rest, build) = match text.split_once('+') {
        Some((rest, build)) => (rest, Some(build)),
        None => (text, None),
    };
    let (core, prerelease) = match rest.split_once('-') {
        Some((core, prerelease)) => (core, Some(prerelease)),
        None => (rest, None),
    };
    if !build.is_none_or(identifiers) || !prerelease.is_none_or(identifiers) {
        return None;
    }
    let number = |part: &str| {
        let plain = !part.is_empty()
            && part.chars().all(|c| c.is_ascii_digit())
            && (part == "0" || !part.starts_with('0'));
        plain.then(|| part.parse::<u64>().ok()).flatten()
    };
    let mut parts = core.split('.').map(number);
    let release = (parts.next()??, parts.next()??, parts.next()??);
    parts.next().is_none().then_some(Version {
        release,
        prerelease,
        build: build.is_some(),
    })
}

/// The bounds of a range `a.b.c <x.y.z` (after `>=`): releases, low below high.
fn parse_range(range: &str) -> Option<(Release, Release)> {
    let (low, high) = range.split_once(" <")?;
    let release = |text: &str| {
        parse_version(text)
            .filter(|v| v.prerelease.is_none() && !v.build)
            .map(|v| v.release)
    };
    let (low, high) = (release(low)?, release(high)?);
    (low < high).then_some((low, high))
}

/// Whether `spec` is the version policy's range: from a tested release up to the next
/// major, or for 0.x up to the next minor (`>=12.1.1 <13.0.0`, `>=0.3.30 <0.4.0`).
pub fn is_tested_range(spec: &str) -> bool {
    spec.strip_prefix(">=")
        .and_then(parse_range)
        .is_some_and(|((major, minor, _), high)| {
            high == if major == 0 {
                (0, minor + 1, 0)
            } else {
                (major + 1, 0, 0)
            }
        })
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

/// A Rust string literal.
fn rust_str(text: &str) -> String {
    format!("{text:?}")
}

#[cfg(test)]
mod tests {
    use super::{PACKAGES, is_tested_range};

    #[test]
    fn every_package_takes_its_tested_version_up_to_the_next_major() {
        for package in PACKAGES {
            assert!(
                package.versions().iter().all(|spec| is_tested_range(spec)),
                "{}: {:?}",
                package.specifier(),
                package.versions()
            );
        }
    }
}
