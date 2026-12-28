//! Runtime support for official Nest packages, one module per package.
//!
//! A package module here reproduces what the package does at run time, against the
//! core's extension points only: [`crate::middleware::Layer`] for the Express middleware
//! a package mounts, the container's classes and hooks, and interceptors. The core
//! (dispatch, container, server) never names a package; generated code wires a package
//! in through the functions its module exports, and the translator decides which ones
//! (`crates/nest-ultrafast-translate/src/packages`). See
//! `docs/architecture.md#packages` for the boundary and how to add a package. The
//! versions below are the ones each was written and difftested against; the build
//! accepts them up to the next major (`docs/architecture.md#version-policy`).
//!
//! - [`serve_static`]: `@nestjs/serve-static` 12.1.1 on Express (`ServeStaticModule.forRoot()`).
//! - [`cache_manager`]: `@nestjs/cache-manager` 12.0.5 (`CacheModule.register()`,
//!   `CacheInterceptor`, the `CACHE_MANAGER` cache).
//! - [`event_emitter`]: `@nestjs/event-emitter` 12.0.3 (`EventEmitterModule.forRoot()`,
//!   `EventEmitter2`, `@OnEvent()` listeners).
//! - [`observe`]: `@nestjs/observe` 0.3.x unconnected (`ObserveModule.forRoot()` with
//!   the placeholders of `nest new`: its notice and the trace id of Nest's log lines).
//! - [`config`]: `@nestjs/config` 12.1.1 (`ConfigModule.forRoot()`'s env files,
//!   `forFeature()`, `registerAs()` and `ConfigService`'s `get`/`getOrThrow`).
//! - [`hbs`]: hbs 4.4.0 on handlebars 4.7.10 (`app.setViewEngine('hbs')`), for templates
//!   of a closed subset of Handlebars; [`crate::views`] renders them.
//! - [`jwt`]: `@nestjs/jwt` 12.0.5 on jsonwebtoken 9.0.3 (`JwtService`'s `sign`,
//!   `signAsync`, `verify`, `verifyAsync` and `decode` with HMAC secrets).
//! - [`file_type`]: file-type 22.3.0's `fileTypeFromBuffer()?.mime`, the detection
//!   `FileTypeValidator` of `@nestjs/common` 12.5.0 to 12.7.2 runs on a file's bytes.
//! - [`multer`]: `@nestjs/platform-express` 12.5.0 to 12.7.x's file uploads on multer
//!   2.5.0 and busboy 1.6.0 (`FileInterceptor` and the others, `MulterModule`'s options).
//! - [`passport`]: `@nestjs/passport` 12.0.2 on passport 0.7.0 with passport-jwt 4.0.1
//!   and passport-local 1.0.0 (strategies' `super()`, `AuthGuard`'s authentication),
//!   reached through [`call`].
//! - `schedule`: `@nestjs/schedule` 12.0.0 to 12.x on cron 4.4.0 (`ScheduleModule.forRoot()`,
//!   `@Cron()`/`@Interval()`/`@Timeout()` jobs, `SchedulerRegistry` on the jobs they
//!   declare), behind the cargo feature `schedule`.
//! - [`throttler`]: `@nestjs/throttler` 6.6.0 to 6.8.x (`ThrottlerModule.forRoot()`/
//!   `forRootAsync()`, `ThrottlerGuard` and classes that extend it, the in-memory
//!   storage, `ThrottlerException`), reached through [`call`] and the storage's methods.
//! - [`typeorm`]: `@nestjs/typeorm` 12.0.3 on TypeORM 1.1.3 or 0.3.31 and node-pg 8.23.1
//!   (`TypeOrmModule.forRoot()`/`forRootAsync()` on Postgres, `DataSource.query()`,
//!   entities, `forFeature()` repositories and their find methods, the find operators
//!   through [`call`]), over the runtime's Postgres client ([`crate::pg`]).
//! - [`zod`]: zod 4.6.7 to 4.x's schemas (`z.object`, `z.string`, `z.number`, ...) and
//!   [`valibot`]: valibot 1.5.0 to 1.x's (`v.object`, `v.pipe`, `v.transform`, ...), as
//!   Nest's Standard Schema pipe and serializer validate with them
//!   ([`crate::standard_schema`]).
//!
//! Besides middleware, a package's classes are classes of the container: generated code
//! gives the container a `di::Factory` for each (with its methods by name, for calls
//! from translated code), and makes enhancers from the container's instances.
//! `di::discovered` (Nest's `DiscoveryService`) lets a lifecycle hook find the
//! application's instances.

pub mod cache_manager;
pub mod config;
pub mod cookie_parser;
pub mod event_emitter;
#[cfg(feature = "file-type")]
pub mod file_type;
pub mod hbs;
pub mod jwt;
pub mod multer;
pub mod observe;
pub mod passport;
#[cfg(feature = "prisma")]
pub mod prisma;
#[cfg(feature = "schedule")]
pub mod schedule;
pub mod serve_static;
pub mod throttler;
pub mod typeorm;
pub mod valibot;
pub mod zod;

use crate::{
    Outcome, Thrown, Value,
    js::{self, path},
};

/// Refuses a function in the data that `method` of a package gets (a DTO imported with
/// `import type` is one after `ValidationPipe`): what the package makes of it is not
/// reproduced. A callback the package takes is none of them.
fn refuse_functions(method: &str, args: &[Value]) -> Result<(), Thrown> {
    fn holds(value: &Value, depth: usize) -> bool {
        match value {
            Value::Array(items) => {
                depth > 0 && items.borrow().iter().any(|item| holds(item, depth - 1))
            }
            Value::Object(object) => {
                let object = object.borrow();
                match object.function() {
                    Some(function) => function.text().is_some(),
                    None => {
                        depth > 0
                            && object.is_plain()
                            && object.entries().any(|(_, item)| holds(item, depth - 1))
                    }
                }
            }
            _ => false,
        }
    }
    if js::Function::any_shown() && args.iter().any(|arg| holds(arg, 8)) {
        return Err(Thrown::unsupported(format!(
            "`{method}()` with a function (what `ValidationPipe` makes of a DTO imported with `import type`)"
        )));
    }
    Ok(())
}

/// A function of a package that the application's translated code calls
/// (`Op::Package`): code the frontend wrote where a package's base class runs
/// (`super(options)` of a passport strategy, `AuthGuard`'s `canActivate`), by name.
pub fn call(function: &str, args: Vec<Value>) -> Outcome {
    match function {
        "passport.strategy" => passport::strategy(args),
        "passport.authenticate" => passport::authenticate(args),
        other if other.starts_with("config.") => config::call(&other["config.".len()..], args),
        other if other.starts_with("typeorm.") => {
            refuse_functions(other, &args)?;
            typeorm::call(&other["typeorm.".len()..], args)
        }
        other if other.starts_with("throttler.") => {
            throttler::call(&other["throttler.".len()..], args)
        }
        other
            if ["ws.", "io.", "gateway."]
                .iter()
                .any(|own| other.starts_with(own)) =>
        {
            crate::gateway::call(other, args)
        }
        #[cfg(feature = "prisma")]
        other if other.starts_with("prisma.") => {
            refuse_functions(other, &args)?;
            prisma::call(&other["prisma.".len()..], args)
        }
        // `job.method(...args)` on a cron job of `SchedulerRegistry`.
        #[cfg(feature = "schedule")]
        "schedule.job" => {
            let mut args = args.into_iter();
            let job = args.next().unwrap_or(Value::Undefined);
            let method = match args.next() {
                Some(Value::String(name)) => name.to_string_lossy(),
                _ => {
                    return Err(Thrown::unsupported(
                        "a cron job call without its method".to_owned(),
                    ));
                }
            };
            crate::di::call_value(&job, &method, &method, args.collect())
        }
        // cron's objects the application makes (`new CronJob()`), luxon's `DateTime`s.
        #[cfg(feature = "schedule")]
        other if other.starts_with("cron.") || other.starts_with("luxon.") => {
            schedule::call(other, args)
        }
        other => Err(Thrown::unsupported(format!(
            "the package function `{other}`"
        ))),
    }
}

/// A file system path an application computed while it started, and what it is
/// relative to. Nest resolves these against the running process; so does the binary.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FsPath {
    /// Relative to the application's directory: a path built from the compiled module's
    /// own location (`dirname(fileURLToPath(import.meta.url))`, `__dirname`). The binary
    /// stands in for those modules: `nest-ultrafast build` writes it to
    /// `<app>/dist/app`, so the application's directory is its directory's parent.
    App(String),
    /// Relative to `process.cwd()` when the application starts (a relative string).
    Cwd(String),
    /// An absolute path.
    Absolute(String),
}

impl FsPath {
    pub fn app(path: &str) -> Self {
        FsPath::App(path.to_owned())
    }

    pub fn cwd(path: &str) -> Self {
        FsPath::Cwd(path.to_owned())
    }

    pub fn absolute(path: &str) -> Self {
        FsPath::Absolute(path.to_owned())
    }

    /// `path.resolve(...)` of the path in this process, as an absolute path.
    pub fn resolve(&self) -> String {
        let cwd = std::env::current_dir()
            .map(|dir| dir.to_string_lossy().into_owned())
            .unwrap_or_else(|_| "/".to_owned());
        match self {
            FsPath::App(relative) => {
                let app = std::env::current_exe()
                    .ok()
                    .and_then(|exe| Some(exe.parent()?.parent()?.to_path_buf()))
                    .map(|dir| dir.to_string_lossy().into_owned())
                    .unwrap_or_else(|| cwd.clone());
                path::resolve(&cwd, &[&app, relative])
            }
            FsPath::Cwd(relative) => path::resolve(&cwd, &[relative]),
            FsPath::Absolute(absolute) => path::resolve(&cwd, &[absolute]),
        }
    }
}
