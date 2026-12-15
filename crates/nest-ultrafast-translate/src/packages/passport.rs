//! `@nestjs/passport`: `PassportModule` imported by itself and `PassportModule.register()`.
//!
//! The module only provides `AuthModuleOptions`, which the build does not let the
//! application inject: the frontend reads `register()`'s options where it is called and
//! accepts only those that change nothing for the strategies nest-ultrafast reproduces
//! (`defaultStrategy`, `session`, `property: 'user'`). What passport does at run time is
//! code the frontend writes where a class extends `PassportStrategy()` or `AuthGuard()`
//! (`Expr::Package`, `nest_ultrafast_runtime::packages::passport`), so the module
//! contributes nothing else to the container.

use nest_ultrafast_lir::packages::passport as engine;

use super::{ModuleShape, Package};
use crate::ir::{PackageModule, Program};

pub struct Passport;

impl Package for Passport {
    fn specifier(&self) -> &'static str {
        engine::SPECIFIER
    }

    fn versions(&self) -> &'static [&'static str] {
        &[">=12.0.2 <13.0.0"]
    }

    fn check(&self, module: &PackageModule, _program: &Program) -> Vec<String> {
        match module.method.as_str() {
            "" | "register" if module.options == serde_json::json!({}) => Vec::new(),
            other => vec![format!(
                "`{}.{other}()` as the IR has it is not supported",
                module.export
            )],
        }
    }

    fn layers(
        &self,
        _module: &PackageModule,
        _program: &Program,
    ) -> Result<Option<serde_json::Value>, String> {
        Ok(None)
    }

    fn module(&self, _module: &PackageModule, _id: &str) -> Result<ModuleShape, String> {
        Ok(ModuleShape::default())
    }

    fn rust_factory(
        &self,
        name: &str,
        _factory: &serde_json::Value,
        _data: &serde_json::Value,
    ) -> Result<String, String> {
        Err(format!(
            "{} has no class `{name}` to create",
            engine::SPECIFIER
        ))
    }
}
