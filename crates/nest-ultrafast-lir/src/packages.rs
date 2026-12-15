//! The shapes of the package data in a program, one module per supported package.
//!
//! [`crate::Program`] itself names no package: [`crate::Package::data`],
//! [`crate::PackageClass::factory`] and [`crate::PackageLayers::config`] are JSON whose
//! shape belongs to the package. The types here are those shapes. The translator's
//! package module writes them and the engine's package module of the same specifier
//! reads them, so both sides agree on one definition, checked with
//! `deny_unknown_fields`, and a change to one is a change of [`crate::LIR_VERSION`].

use serde::{Deserialize, Serialize};

/// Reads package data of shape `T`.
pub fn read<T: for<'de> Deserialize<'de>>(
    value: &serde_json::Value,
    what: &str,
) -> Result<T, String> {
    T::deserialize(value).map_err(|error| format!("{what} is invalid: {error}"))
}

/// Writes package data.
pub fn write<T: Serialize>(value: &T) -> serde_json::Value {
    serde_json::to_value(value).expect("package data always serializes")
}

/// The factory data of a class that needs none: `{}`. (Not `null`, which an
/// `Option<serde_json::Value>` reads back as no factory at all.)
pub fn no_data() -> serde_json::Value {
    serde_json::Value::Object(serde_json::Map::new())
}

/// `@nestjs/serve-static`
pub mod serve_static {
    use serde::{Deserialize, Serialize};

    pub const SPECIFIER: &str = "@nestjs/serve-static";

    /// What `ServeStaticModule.forRoot(...options)` mounts in `onModuleInit`
    /// ([`crate::PackageLayers::config`]).
    #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    pub struct Layers {
        pub options: Vec<Options>,
        /// `app.setGlobalPrefix()`'s prefix as given (`''` without one).
        pub global_prefix: String,
    }

    /// One options object: the keys the application gave (`None`: the package's
    /// default).
    #[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    pub struct Options {
        pub root_path: Option<FsPath>,
        pub serve_root: Option<String>,
        pub use_global_prefix: bool,
        pub exclude: Vec<String>,
        pub fallthrough: Option<bool>,
        pub redirect: Option<bool>,
        pub accept_ranges: Option<bool>,
        pub cache_control: Option<bool>,
        pub etag: Option<bool>,
        pub dotfiles: Option<Dotfiles>,
        pub extensions: Option<Vec<String>>,
        pub immutable: Option<bool>,
        /// `false` is empty, a string a list of one.
        pub index: Option<Vec<String>>,
        pub last_modified: Option<bool>,
        /// Milliseconds.
        pub max_age: Option<f64>,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(rename_all = "camelCase")]
    pub enum Dotfiles {
        Allow,
        Deny,
        Ignore,
    }

    /// A path the application computed, and what it is relative to.
    #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    pub struct FsPath {
        pub base: Base,
        pub path: String,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(rename_all = "camelCase")]
    pub enum Base {
        /// The application's directory.
        App,
        /// `process.cwd()`
        Cwd,
        Absolute,
    }
}

/// `@nestjs/cache-manager`
pub mod cache_manager {
    use serde::{Deserialize, Serialize};

    pub const SPECIFIER: &str = "@nestjs/cache-manager";

    /// The package class that is the `CACHE_MANAGER` of one `CacheModule.register()`.
    pub const CACHE_MANAGER: &str = "CACHE_MANAGER";
    /// `CacheInterceptor`: its factory has no data ([`super::no_data`]).
    pub const CACHE_INTERCEPTOR: &str = "CacheInterceptor";

    /// The factory of a [`CACHE_MANAGER`] class: `register()`'s options.
    #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    pub struct CacheManager {
        /// Milliseconds.
        pub ttl: Option<f64>,
    }
}

/// `@nestjs/event-emitter`
pub mod event_emitter {
    use serde::{Deserialize, Serialize};

    pub const SPECIFIER: &str = "@nestjs/event-emitter";

    /// The emitter of one `EventEmitterModule.forRoot()`: its factory has no data
    /// ([`super::no_data`]).
    pub const EVENT_EMITTER: &str = "EventEmitter2";
    /// The `EventSubscribersLoader` of one `forRoot()`, which subscribes the
    /// [`Data::listeners`] when the application bootstraps: its factory has no data
    /// ([`super::no_data`]).
    pub const LOADER: &str = "EventSubscribersLoader";

    /// [`crate::Package::data`]
    #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    pub struct Data {
        /// Every `@OnEvent()` of the application: each class's methods in declaration
        /// order, each method's decorators bottom to top.
        pub listeners: Vec<Listener>,
    }

    #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    pub struct Listener {
        /// The graph index of the class whose method it is.
        pub class: u32,
        pub method: String,
        pub event: String,
        pub priority: f64,
        pub prepend: bool,
    }
}

/// `@nestjs/observe`
pub mod observe {
    use serde::{Deserialize, Serialize};

    pub const SPECIFIER: &str = "@nestjs/observe";

    /// The `ObserveAgentWorker` of one `ObserveModule.forRoot()`: its factory data is
    /// [`Agent`].
    pub const AGENT: &str = "ObserveAgentWorker";

    /// The factory of an [`AGENT`] class: `forRoot()`'s options, as far as they decide
    /// what the agent does unconnected.
    #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    pub struct Agent {
        pub app_key: Credential,
        pub app_secret: Credential,
        /// `enabled` (`true` without it).
        pub enabled: bool,
    }

    /// `appKey` or `appSecret`: the literal, or `process.env.NAME ?? literal`.
    #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    pub struct Credential {
        pub env: Option<EnvRead>,
        pub value: String,
    }

    /// `process.env.NAME` with `??` or (`empty_falls_back`) `||`.
    #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    pub struct EnvRead {
        pub name: String,
        pub empty_falls_back: bool,
    }

    /// [`crate::Package::data`]
    #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    pub struct Data {
        /// Whether `NestFactory.create()` got the `instrument` of `createObserveModule()`.
        pub instrument: bool,
    }
}

/// `@nestjs/config`
pub mod config {
    use serde::{Deserialize, Serialize};

    pub const SPECIFIER: &str = "@nestjs/config";

    /// The `ConfigService` provider of one `ConfigModule.forRoot()` or `forFeature()`:
    /// its factory data is [`Service`].
    pub const SERVICE: &str = "ConfigService";

    /// The factory of a [`SERVICE`] class: its dependencies are the values of the
    /// module's configuration factories, in order.
    #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    pub struct Service {
        /// The name `registerAs()` gave each factory; `None` for a plain factory.
        pub namespaces: Vec<Option<String>>,
    }

    /// [`crate::Package::data`]
    #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    pub struct Data {
        /// What the application's `ConfigModule.forRoot()` does before it starts, if
        /// it calls it.
        pub root: Option<Root>,
    }

    /// `ConfigModule.forRoot()`'s options that decide the environment.
    #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    pub struct Root {
        /// `envFilePath`; `None`: `.env` of the working directory.
        pub env_files: Option<Vec<EnvFile>>,
        pub ignore_env_file: bool,
        /// `override`
        pub override_env: bool,
        pub skip_process_env: bool,
    }

    /// A path of `envFilePath`, and how the application wrote it.
    #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    pub struct EnvFile {
        pub base: Base,
        pub path: String,
        pub shown: String,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(rename_all = "camelCase")]
    pub enum Base {
        /// The application's directory.
        App,
        /// `process.cwd()`
        Cwd,
        Absolute,
    }
}

/// `@nestjs/jwt`
pub mod passport {
    pub const SPECIFIER: &str = "@nestjs/passport";
}

pub mod typeorm {
    pub const SPECIFIER: &str = "@nestjs/typeorm";

    /// The `DataSource` provider of one `TypeOrmModule.forRoot[Async]()`: its factory
    /// data is `{ "metadata": "<JSON of the entity classes>" }`; it reads the module's
    /// options when it is created. A repository's factory data is `{ "entity": "User" }`.
    pub const DATA_SOURCE: &str = "DataSource";

    /// The token of the module's options.
    pub const OPTIONS: &str = "TYPEORM_MODULE_OPTIONS";

    /// The suffix of a repository's token and class (`UserRepository`, from
    /// `getRepositoryToken(User)`) in `TypeOrmModule.forFeature([User])`.
    pub const REPOSITORY: &str = "Repository";
}

pub mod jwt {
    pub const SPECIFIER: &str = "@nestjs/jwt";

    /// The `JwtService` provider of one `JwtModule` (no factory data: it reads the
    /// module's options at run time).
    pub const SERVICE: &str = "JwtService";

    /// The token of the module's options (`@Optional() @Inject(JWT_MODULE_OPTIONS)`).
    pub const OPTIONS: &str = "JWT_MODULE_OPTIONS";
}
