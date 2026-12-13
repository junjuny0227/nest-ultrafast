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
//! What a package can contribute so far:
//!
//! - [`Package::check`]: build errors about a module call that need the whole program
//!   (the global prefix, path syntax), located at the call;
//! - [`Package::on_module_init`]: the middleware its module mounts in `onModuleInit`
//!   (Rust code for [`nest_ultrafast_runtime::middleware::Layer`]s), which the
//!   generated `App` gets in Nest's hook order.
//!
//! A package module is a module of the container like any other (it takes part in the
//! scan, the module order and the hook order), with no providers or exports the
//! application can see. Packages that export providers or contribute decorators and
//! enhancers extend this trait (see the architecture document).

mod serve_static;

use crate::{
    ir::{PackageModule, Program},
    wiring::Diagnostic,
};

/// The diagnostic code of a package API the build does not support
/// (docs/diagnostics.md). The frontend reports most of them; these need the IR.
pub const PACKAGE_CODE: &str = "NU0010";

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
}

/// Every supported package.
pub static PACKAGES: &[&dyn Package] = &[&serve_static::ServeStatic];

/// The support for `specifier`, if there is one.
pub fn lookup(specifier: &str) -> Option<&'static dyn Package> {
    PACKAGES
        .iter()
        .copied()
        .find(|package| package.specifier() == specifier)
}

/// The support of a module call, or why the translator cannot have it.
fn support(module: &PackageModule) -> Result<&'static dyn Package, String> {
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
