//! The engine's side of the supported packages, one module each, behind one small
//! registry ([`PACKAGES`]), as the translator's (`nest_ultrafast_translate::packages`)
//! and the runtime's (`nest_ultrafast_runtime::packages`) are.
//!
//! The engine links every supported package: it is built once, before any application
//! exists. The program names the packages an application uses
//! ([`lir::Program::packages`]) and carries their data in the shapes of
//! `nest_ultrafast_lir::packages`; each module here turns that data into what the
//! native backend's generated code would have built: the container's factories of the
//! package's classes, the middleware its module mounts in `onModuleInit`, the
//! enhancers made from its enhancer classes, and what it does before the application's
//! code runs. Nothing else in the engine names a
//! package.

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

use nest_ultrafast_lir as lir;
use nest_ultrafast_runtime::{
    di::{Container, Factory, Role},
    middleware::Layer,
    pipeline,
};

/// Which list an enhancer is in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Guard,
    Interceptor,
    Pipe,
}

/// A guard, interceptor or pipe a package made.
pub enum Enhancer {
    Guard(pipeline::Guard),
    Interceptor(pipeline::Interceptor),
    Pipe(pipeline::Pipe),
}

/// Where the container keeps an enhancer class's instance.
pub struct InstanceOf<'c> {
    pub container: &'c Container,
    pub module: usize,
    pub class: usize,
    pub role: Role,
}

/// What the engine knows about one package.
pub trait Package: Sync {
    /// The import specifier, as [`lir::Package::specifier`] has it.
    fn specifier(&self) -> &'static str;

    /// The factory of the package's class `name` from its factory data; `data` is the
    /// package's [`lir::Package::data`].
    fn factory(
        &self,
        name: &str,
        factory: &serde_json::Value,
        data: &'static serde_json::Value,
    ) -> Result<Factory, String>;

    /// What the package does when the application's code is loaded, before anything
    /// else runs (`ConfigModule.forRoot()` reads its env files then); `data` is the
    /// package's [`lir::Package::data`]. An error ends the process before it starts.
    fn start(&self, _data: &serde_json::Value) -> Result<(), String> {
        Ok(())
    }

    /// The middleware of [`lir::PackageLayers::config`].
    fn layers(&self, _config: &serde_json::Value) -> Result<Vec<Box<dyn Layer>>, String> {
        Err(format!("{} mounts no middleware", self.specifier()))
    }

    /// The enhancer that the enhancer class `name` is, as a `kind`.
    fn enhancer(
        &self,
        name: &str,
        _kind: Kind,
        _instance: InstanceOf<'_>,
    ) -> Result<Enhancer, String> {
        Err(format!("`{name}` of {} is no enhancer", self.specifier()))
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

/// The engine's support for package `index` of the program.
pub fn of(program: &lir::Program, index: u32) -> Result<&'static dyn Package, String> {
    let specifier = &program.packages[index as usize].specifier;
    PACKAGES
        .iter()
        .copied()
        .find(|package| package.specifier() == specifier)
        .ok_or_else(|| format!("this engine does not support {specifier}"))
}
