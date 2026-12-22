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

pub mod multer {
    use serde::{Deserialize, Serialize};

    pub const SPECIFIER: &str = "@nestjs/platform-express";

    /// The token of `MulterModule`'s options (`@Optional() @Inject(MULTER_MODULE_OPTIONS)`).
    pub const OPTIONS: &str = "MULTER_MODULE_OPTIONS";

    /// The class name Nest's messages would show (`mixin()` names it with a random id).
    pub const INTERCEPTOR: &str = "MixinInterceptor";

    /// One interceptor class (`FileInterceptor('file', options)` and the others), as
    /// `frontend/lib/packages/multer.mjs` writes its options.
    #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    pub struct Interceptor {
        pub accept: Accept,
        pub local: Local,
        pub release: Release,
    }

    #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
    #[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
    pub enum Accept {
        Single {
            name: String,
        },
        Array {
            name: String,
            #[serde(rename = "maxCount")]
            max_count: Option<f64>,
        },
        Fields {
            fields: Vec<(String, Option<f64>)>,
        },
        None,
        Any,
    }

    /// The interceptor's own options, as literals.
    #[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    pub struct Local {
        /// Absent: no `limits` key; `null`: `limits: null` (or `undefined`); else its
        /// entries, each value a number, `null`, `"undefined"`, `"NaN"`,
        /// `"Infinity"` or `"-Infinity"`.
        #[serde(default, skip_serializing_if = "Option::is_none", with = "present")]
        pub limits: Option<Option<Vec<(String, serde_json::Value)>>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub preserve_path: Option<serde_json::Value>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub def_param_charset: Option<serde_json::Value>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub def_charset: Option<serde_json::Value>,
    }

    /// Which differences of the installed release apply.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
    pub struct Release {
        /// 12.6.1 or later.
        #[serde(rename = "from1261")]
        pub from_12_6_1: bool,
        /// 12.7.0 or later.
        #[serde(rename = "from1270")]
        pub from_12_7_0: bool,
    }

    /// `Option<Option<T>>` with `null` kept apart from an absent key.
    mod present {
        use serde::{Deserialize, Deserializer, Serialize, Serializer};

        pub fn serialize<S: Serializer, T: Serialize>(
            value: &Option<Option<T>>,
            serializer: S,
        ) -> Result<S::Ok, S::Error> {
            match value {
                Some(inner) => inner.serialize(serializer),
                None => serializer.serialize_none(),
            }
        }

        pub fn deserialize<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
            deserializer: D,
        ) -> Result<Option<Option<T>>, D::Error> {
            Option::<T>::deserialize(deserializer).map(Some)
        }
    }
}

pub mod jwt {
    pub const SPECIFIER: &str = "@nestjs/jwt";

    /// The `JwtService` provider of one `JwtModule` (no factory data: it reads the
    /// module's options at run time).
    pub const SERVICE: &str = "JwtService";

    /// The token of the module's options (`@Optional() @Inject(JWT_MODULE_OPTIONS)`).
    pub const OPTIONS: &str = "JWT_MODULE_OPTIONS";
}

/// `@nestjs/schedule` (M17). The translator writes none of these yet: the frontend
/// refuses every form of the package until its readers land.
pub mod schedule {
    use serde::{Deserialize, Serialize};

    pub const SPECIFIER: &str = "@nestjs/schedule";

    /// The `SchedulerRegistry` of `ScheduleModule.forRoot()` (the module exports it): its
    /// factory has no data ([`super::no_data`]).
    pub const REGISTRY: &str = "SchedulerRegistry";
    /// The `SchedulerOrchestrator` of `forRoot()`, which mounts the [`Data::jobs`] in
    /// `onApplicationBootstrap` and stops them in `beforeApplicationShutdown`: its factory
    /// has no data ([`super::no_data`]).
    pub const ORCHESTRATOR: &str = "SchedulerOrchestrator";

    /// [`crate::Package::data`]
    #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    pub struct Data {
        pub options: Options,
        /// Every `@Cron()`, `@Interval()` and `@Timeout()` method in the order
        /// `ScheduleExplorer` finds them: controllers, then providers, each class's
        /// methods as `getAllMethodNames()` lists them. The orchestrator mounts the
        /// timeouts, then the intervals, then the cron jobs, each kind in this order.
        pub jobs: Vec<Job>,
    }

    /// `forRoot()`'s options: which kinds of job it mounts (`true` without the key).
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    pub struct Options {
        pub cron_jobs: bool,
        pub intervals: bool,
        pub timeouts: bool,
    }

    /// One scheduled method.
    #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    pub struct Job {
        /// The graph index of the class whose method it is.
        pub class: u32,
        pub method: String,
        pub kind: Kind,
    }

    /// The decorator and its arguments, as the application gave them (`None`: the
    /// option is absent; the runtime applies the defaults cron and the package do).
    #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
    #[serde(
        tag = "kind",
        rename_all = "camelCase",
        rename_all_fields = "camelCase",
        deny_unknown_fields
    )]
    pub enum Kind {
        /// `@Cron(source, options)`
        Cron {
            /// The cron expression as written (`CronExpression.X` folded to its value), or
            /// read from the environment ([`Text::Env`]).
            source: Text,
            zone: Zone,
            /// `name` (a random UUID when it is absent or empty).
            name: Option<String>,
            wait_for_completion: bool,
            /// Milliseconds (250 when absent).
            threshold: Option<f64>,
            disabled: bool,
            /// Milliseconds.
            initial_delay: Option<f64>,
            unref_timeout: bool,
            /// The cron @nestjs/schedule loads (`cron.mjs` in the frontend reads its version).
            release: Release,
        },
        /// `@Interval([name,] ms)`
        Interval { name: Option<String>, ms: f64 },
        /// `@Timeout([name,] ms)`
        Timeout { name: Option<String>, ms: f64 },
    }

    /// The cron release a job's `CronTime` behaves as (M17b): the changes of `time.js`
    /// after 4.4.0 as switches, `true` when the installed copy has them.
    #[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    pub struct Release {
        /// cron 4.4.1 and later.
        pub repeated_hour_fix: bool,
        /// cron 4.4.2 and later.
        pub southern_jump_fix: bool,
    }

    /// A string argument of `@Cron()`: a constant, or (M17b) a module-level value Node
    /// computes from the environment where the class is defined. The application cannot
    /// assign `process.env` and the build refuses this form next to @nestjs/config (whose
    /// env files load partway through loading the files), so the runtime reads the same
    /// variable when it mounts the job and gets the value Node's decorator got.
    #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
    #[serde(untagged)]
    pub enum Text {
        /// As written (constants folded).
        Constant(String),
        Env(EnvText),
    }

    impl From<&str> for Text {
        fn from(text: &str) -> Text {
            Text::Constant(text.to_owned())
        }
    }

    impl From<String> for Text {
        fn from(text: String) -> Text {
            Text::Constant(text)
        }
    }

    /// `process.env.<env> ?? <fallback>` or `process.env.<env> || <fallback>`.
    #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    pub struct EnvText {
        pub env: String,
        pub fallback: String,
        pub operator: EnvOperator,
    }

    /// How [`EnvText::fallback`] replaces the variable.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
    pub enum EnvOperator {
        /// `??`: when it is not set.
        #[serde(rename = "??")]
        Nullish,
        /// `||`: when it is not set or empty.
        #[serde(rename = "||")]
        Or,
    }

    /// Where a cron job's wall clock is.
    #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
    #[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
    pub enum Zone {
        /// Neither `timeZone` nor `utcOffset`: the process's zone
        /// (`Intl.DateTimeFormat().resolvedOptions().timeZone`) when the job is created.
        System,
        /// `timeZone`, as written or read from the environment ([`Text::Env`]).
        Named { name: Text },
        /// `utcOffset`, in minutes.
        UtcOffset { minutes: f64 },
    }
}

/// `@nestjs/throttler` (M17). The translator writes none of these yet: the frontend
/// refuses every form of the package until its readers land.
pub mod throttler {
    use serde::{Deserialize, Serialize};

    pub const SPECIFIER: &str = "@nestjs/throttler";

    /// The token of the module's options (`THROTTLER:MODULE_OPTIONS`,
    /// `@InjectThrottlerOptions()`).
    pub const OPTIONS: &str = "THROTTLER:MODULE_OPTIONS";
    /// The token of the storage (a `Symbol('ThrottlerStorage')` in the package, which
    /// `ThrottlerGuard` injects): the in-memory [`STORAGE_SERVICE`], the only storage
    /// nest-ultrafast reproduces.
    pub const STORAGE: &str = "ThrottlerStorage";
    /// `ThrottlerStorageService`: its factory data is [`Storage`].
    pub const STORAGE_SERVICE: &str = "ThrottlerStorageService";
    /// `ThrottlerGuard`: an application class of the frontend's (its `canActivate` and
    /// the methods it calls are code the frontend writes), never a package class here.
    pub const GUARD: &str = "ThrottlerGuard";

    /// The metadata keys `@Throttle()` and `@SkipThrottle()` write on a class or route
    /// handler, each followed by a throttler's name (`THROTTLER:LIMITdefault`).
    pub const LIMIT: &str = "THROTTLER:LIMIT";
    pub const TTL: &str = "THROTTLER:TTL";
    pub const BLOCK_DURATION: &str = "THROTTLER:BLOCK_DURATION";
    pub const TRACKER: &str = "THROTTLER:TRACKER";
    pub const KEY_GENERATOR: &str = "THROTTLER:KEY_GENERATOR";
    pub const SKIP: &str = "THROTTLER:SKIP";

    /// The factory of the [`STORAGE_SERVICE`] of one `ThrottlerModule`.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    pub struct Storage {
        /// 6.8.0 or later: an expired block is lifted before the hit is recorded
        /// (`MODELLED_IN.throttlerBlockOrder`); after it before.
        pub reset_before_hit: bool,
    }
}
