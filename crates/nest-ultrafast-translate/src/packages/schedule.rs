//! `@nestjs/schedule` (M17): not supported yet.
//!
//! The frontend refuses every form of the package until the schedule layer lands (M17
//! b3: `ScheduleModule.forRoot()`, `@Cron()`/`@Interval()`/`@Timeout()` methods as
//! [`nest_ultrafast_lir::packages::schedule::Data`], the `SchedulerRegistry` and
//! `SchedulerOrchestrator` classes), so no IR names it. Should one, every hook here
//! refuses it: nothing is lowered for it.

use nest_ultrafast_lir::packages::schedule as engine;

use super::Package;
use crate::ir::{PackageModule, Program};

pub struct Schedule;

impl Package for Schedule {
    fn specifier(&self) -> &'static str {
        engine::SPECIFIER
    }

    fn versions(&self) -> &'static [&'static str] {
        &[">=12.0.0 <13.0.0"]
    }

    fn check(&self, module: &PackageModule, _program: &Program) -> Vec<String> {
        vec![format!(
            "`{}.{}()` of {} is not supported yet",
            module.export,
            module.method,
            engine::SPECIFIER
        )]
    }

    fn layers(
        &self,
        _module: &PackageModule,
        _program: &Program,
    ) -> Result<Option<serde_json::Value>, String> {
        Err(format!("{} is not supported yet", engine::SPECIFIER))
    }

    fn module(&self, _module: &PackageModule, _id: &str) -> Result<super::ModuleShape, String> {
        Err(format!("{} is not supported yet", engine::SPECIFIER))
    }

    fn rust_factory(
        &self,
        name: &str,
        _factory: &serde_json::Value,
        _data: &serde_json::Value,
    ) -> Result<String, String> {
        Err(format!(
            "{} has no class `{name}` to create yet",
            engine::SPECIFIER
        ))
    }
}
