//! `@nestjs/typeorm` 12.0.3 on TypeORM 1.1.3 (and 0.3.31, whose statements and results
//! for these forms are the same) with node-pg 8.23.1 (the `pg` driver,
//! [`crate::pg`]): the data source of `TypeOrmModule.forRoot()`/`forRootAsync()` and
//! `DataSource.query()`.
//!
//! **Startup** ([`data_source`]): `TypeOrmCoreModule`'s `DataSource` provider gets the
//! module's options (`TYPEORM_MODULE_OPTIONS`: `forRoot()`'s object or what
//! `forRootAsync()`'s factory returned) and runs `new DataSource(options).initialize()`
//! for the postgres driver: it creates the pool and takes one connection
//! (`pool.connect()`, released at once), then runs `SELECT version()`, `SELECT * FROM
//! current_database()` when neither `url` nor `database` names the database, and
//! `SELECT * FROM current_schema()` on one query runner, and `afterConnect()` takes and
//! releases a connection again (no SQL without entities). The options the runtime does
//! not reproduce are refused before anything connects, naming the option. A database that
//! cannot be reached is refused too: @nestjs/typeorm would log the error with its V8 stack
//! and retry `retryAttempts` (9) times every `retryDelay` (3000) ms.
//!
//! **`dataSource.query(sql, parameters)`** ([`DataSource::query`]): a query runner of
//! its own takes a pooled connection, runs the query as node-pg does (simple protocol
//! without parameters, extended with them; rows as objects through pg-types), and gives
//! the connection back; the result is `raw.rows`, or `[raw.rows, raw.rowCount]` for
//! `UPDATE` and `DELETE`, and `undefined` for several statements (node-pg gives an array
//! of results). A failure is TypeORM's `QueryFailedError`, whose `message` is the
//! server's (`driverError.toString()` without `error: `); its own properties (`query`,
//! `parameters`, `driverError`, the server's fields) are not reproduced, so printing it
//! is refused.
//!
//! **Shutdown**: `TypeOrmCoreModule.onApplicationShutdown()` destroys the data source:
//! `pool.end()` closes every idle connection with `Terminate`.
//!
//! **Entities and repositories** (M13 T2): the data source registers the entity classes
//! its `entities` option lists ([`entity::Metadata`], read by the frontend from the
//! decorators); with a uuid-generated column `afterConnect()` runs `CREATE EXTENSION IF
//! NOT EXISTS "uuid-ossp"`. `TypeOrmModule.forFeature([E])` provides `ERepository`
//! ([`repository`]), whose find methods write the SQL of [`find`] and hydrate the rows
//! into entities ([`entity::hydrate`]).

mod entity;
mod find;
mod migrate;
mod persist;
mod qb;

use std::sync::Arc;

pub use entity::call;
use entity::{Entity, Metadata};
use find::Execute;

use crate::{
    Outcome,
    di::{self, Factory, Injected, Instance},
    exception::Thrown,
    io,
    js::{self, JsString, Object, Value, promise::Promise, uri},
    pg::{self, Config, Pool, QueryError, Results},
};

/// The options `TypeOrmModule.forRoot()` takes that the runtime reproduces (any other
/// one is refused at startup), with what each must be.
const OPTIONS: &[&str] = &[
    "type",
    "url",
    "host",
    "port",
    "username",
    "password",
    "database",
    "synchronize",
    "migrationsRun",
    "migrations",
    "logging",
    "entities",
    "autoLoadEntities",
    "retryAttempts",
    "retryDelay",
];

fn refuse(what: impl Into<String>) -> Thrown {
    Thrown::unsupported(what.into())
}

/// The `DataSource` provider of a `TypeOrmModule.forRoot[Async]()`: dependency 0 is the
/// module's options; `metadata` is the JSON of the application's entity classes.
pub fn data_source(metadata: &'static str) -> Factory {
    Factory::new(move |deps: &[Injected]| {
        let options = match deps.first() {
            Some(Injected::Value(value)) => value.clone(),
            _ => return Err(refuse("TypeORM options that are no object")),
        };
        let metadata = Metadata::parse(metadata)?;
        let source = DataSource::initialize(&options, &metadata)?;
        Ok(Arc::new(source) as Instance)
    })
    .dispatch(DataSource::dispatch)
    .on_application_shutdown(|instance, _signal| {
        let this = di::cast::<DataSource>(instance);
        Ok(this.destroy())
    })
}

/// An initialized data source on its pool, with the entities it registered.
pub struct DataSource {
    pool: Arc<Pool>,
    entities: Vec<Arc<Entity>>,
    legacy: bool,
}

/// The connection settings TypeORM's postgres driver hands node-pg, whether it knows
/// the database's name without asking the server, and the entity classes listed.
struct Settings {
    config: Config,
    database_known: bool,
    entities: Vec<String>,
    /// `migrationsRun: true`, with the migrations listed.
    migrations: Option<Vec<migrate::Migration>>,
}

/// An option's value, `None` for absent or `undefined`.
fn option(options: &Value, key: &str) -> Result<Option<Value>, Thrown> {
    Ok(match js::get(options, key)? {
        Value::Undefined => None,
        value => Some(value),
    })
}

/// `process.env[name]` when it is a non-empty string (node-pg's `val()` skips falsy ones).
fn env(name: &str) -> Option<String> {
    crate::env::var(name).filter(|value| !value.is_empty())
}

/// What a string option holds, or a refusal naming it.
fn string_option(options: &Value, key: &str) -> Result<Option<String>, Thrown> {
    match option(options, key)? {
        None => Ok(None),
        Some(Value::String(text)) => Ok(Some(text.to_string_lossy())),
        Some(_) => Err(refuse(format!(
            "a TypeORM `{key}` option that is no string"
        ))),
    }
}

/// Reads `options` as TypeORM 1.1.3 and node-pg 8.23.1 would, refusing what is not
/// reproduced.
fn settings(options: &Value) -> Result<Settings, Thrown> {
    let Value::Object(object) = options else {
        return Err(refuse("TypeORM options that are no object"));
    };
    let keys: Vec<String> = object
        .borrow()
        .entries()
        .map(|(key, _)| key.to_string_lossy())
        .collect();
    for key in &keys {
        if !OPTIONS.contains(&key.as_str()) && !matches!(js::get(options, key)?, Value::Undefined) {
            return Err(refuse(format!(
                "the TypeORM option `{key}` (nest-ultrafast reads {})",
                OPTIONS
                    .iter()
                    .map(|o| format!("`{o}`"))
                    .collect::<Vec<_>>()
                    .join(", ")
            )));
        }
    }
    match option(options, "type")? {
        Some(Value::String(text)) if text.to_string_lossy() == "postgres" => {}
        Some(Value::String(text)) => {
            return Err(refuse(format!(
                "the TypeORM driver `{}` (only `postgres` is reproduced)",
                text.to_string_lossy()
            )));
        }
        _ => return Err(refuse("TypeORM options without `type: 'postgres'`")),
    }
    for key in ["synchronize", "logging", "autoLoadEntities"] {
        match option(options, key)? {
            None | Some(Value::Bool(false)) => {}
            Some(_) => {
                return Err(refuse(format!(
                    "the TypeORM option `{key}` other than `false` (not supported yet)"
                )));
            }
        }
    }
    let mut listed = Vec::new();
    match option(options, "migrations")? {
        None => {}
        Some(Value::Array(items)) => {
            let items = items.borrow().clone();
            for item in &items {
                match migrate::of(item)? {
                    Some(found) => listed.extend(found),
                    None => {
                        return Err(refuse(
                            "a TypeORM `migrations` entry that is no migration class (paths are read at build time from `join(__dirname, '<glob>')` only)",
                        ));
                    }
                }
            }
        }
        Some(_) => return Err(refuse("TypeORM `migrations` that are no array")),
    }
    let migrations = match option(options, "migrationsRun")? {
        None | Some(Value::Bool(false)) => None,
        Some(Value::Bool(true)) => {
            migrate::check(&mut listed)?;
            Some(listed)
        }
        Some(_) => {
            return Err(refuse(
                "a TypeORM `migrationsRun` option that is no boolean",
            ));
        }
    };
    let entities = match option(options, "entities")? {
        None => Vec::new(),
        Some(Value::Array(items)) => {
            let items = items.borrow().clone();
            let mut names = Vec::new();
            for item in &items {
                match entity::class_of(item) {
                    Some(name) => names.push(name),
                    None => {
                        return Err(refuse(
                            "a TypeORM `entities` entry that is no entity class (glob paths and schemas are not supported yet)",
                        ));
                    }
                }
            }
            names
        }
        Some(_) => return Err(refuse("TypeORM `entities` that are no array")),
    };
    let port: Option<String> = match option(options, "port")? {
        None => None,
        Some(Value::Number(n)) => Some(js::number::to_string(n)),
        Some(Value::String(s)) => Some(s.to_string_lossy()),
        Some(_) => return Err(refuse("a TypeORM `port` option that is no number")),
    };
    let (config, database_known) = pg_config(
        string_option(options, "url")?,
        string_option(options, "username")?,
        string_option(options, "password")?,
        string_option(options, "host")?,
        port,
        string_option(options, "database")?,
    )?;
    Ok(Settings {
        config,
        database_known,
        entities,
        migrations,
    })
}

/// node-pg 8.23.1's connection parameters (`ConnectionParameters`) from a connection
/// string and the separate options, with its environment fallbacks and defaults, and
/// whether the options named a database. Also `@prisma/adapter-pg`'s pool options.
pub(crate) fn pg_config(
    url: Option<String>,
    mut user: Option<String>,
    mut password: Option<String>,
    mut host: Option<String>,
    mut port: Option<String>,
    mut database: Option<String>,
) -> Result<(Config, bool), Thrown> {
    // Environment variables node-pg reads besides the connection's address.
    for name in [
        "PGSSLMODE",
        "PGAPPNAME",
        "PGOPTIONS",
        "PGBINARY",
        "PGREPLICATION",
        "PGCLIENT_ENCODING",
        "PGSSLNEGOTIATION",
    ] {
        if crate::env::var(name).is_some_and(|v| !(name == "PGSSLMODE" && v == "disable")) {
            return Err(refuse(format!(
                "the environment variable `{name}`, which node-pg reads (only the connection's address and credentials are reproduced)"
            )));
        }
    }
    // `connectionString: url` first, its parts over the other options.
    let mut database_known = database.as_deref().is_some_and(|d| !d.is_empty());
    if let Some(url) = url {
        let parts = parse_url(&url)?;
        user = Some(parts.user);
        password = Some(parts.password);
        host = Some(parts.host);
        port = Some(parts.port);
        database = parts.database;
        // `DriverUtils.buildDriverOptions(options).database`: the URL's path.
        database_known = database.is_some();
    }
    // node-pg's `val(key)`: the option when truthy, else `PG<KEY>`, else the default.
    let truthy = |v: Option<String>| v.filter(|s| !s.is_empty());
    let user = truthy(user)
        .or_else(|| env("PGUSER"))
        .or_else(|| env("USER"))
        .ok_or_else(|| {
            refuse("a database user that is neither configured nor in `PGUSER`/`USER`")
        })?;
    let database = truthy(database)
        .or_else(|| env("PGDATABASE"))
        .unwrap_or_else(|| user.clone());
    let port_text = truthy(port)
        .or_else(|| env("PGPORT"))
        .unwrap_or_else(|| "5432".to_owned());
    let port = match js::parse_int(&Value::str(&port_text), true)? {
        Value::Number(n) if (0.0..65536.0).contains(&n) => n as u16,
        _ => return Err(refuse(format!("the database port `{port_text}`"))),
    };
    let host = truthy(host)
        .or_else(|| env("PGHOST"))
        .unwrap_or_else(|| "localhost".to_owned());
    if host.starts_with('/') {
        return Err(refuse("a database on a Unix socket"));
    }
    let password = truthy(password).or_else(|| env("PGPASSWORD"));
    Ok((
        Config {
            host,
            port,
            user,
            password,
            database,
        },
        database_known,
    ))
}

struct UrlParts {
    user: String,
    password: String,
    host: String,
    port: String,
    database: Option<String>,
}

/// pg-connection-string 2.x's `parse(url)` for what the runtime reproduces: no query
/// parameters (`?sslmode=...` and the like), no socket.
fn parse_url(text: &str) -> Result<UrlParts, Thrown> {
    let refused = || refuse(format!("the database URL form `{}`", redact(text)));
    // pg-connection-string re-encodes a URL with a space or a malformed `%` escape
    // (`encodeURI`), and reads one that starts with `/` as a socket directory.
    let bytes = text.as_bytes();
    let malformed = bytes.iter().enumerate().any(|(i, &b)| {
        b == b'%'
            && !(bytes.get(i + 1).is_some_and(u8::is_ascii_hexdigit)
                && bytes.get(i + 2).is_some_and(u8::is_ascii_hexdigit))
    });
    if text.starts_with('/') || text.contains(' ') || malformed {
        return Err(refused());
    }
    let base = url::Url::parse("postgres://base").expect("a valid base");
    let url = url::Url::options()
        .base_url(Some(&base))
        .parse(text)
        .map_err(|_| refused())?;
    if url.query().is_some() || url.scheme() == "socket" {
        return Err(refuse(format!(
            "query parameters or a socket in the database URL `{}` (only user, password, host, port and database are reproduced; TLS is not supported)",
            redact(text)
        )));
    }
    let decode = |s: &str| {
        uri::decode_uri_component(&JsString::from(s))
            .map(|s| s.to_string_lossy())
            .ok_or_else(refused)
    };
    let hostname = url.host_str().unwrap_or("");
    let hostname = hostname
        .strip_prefix('[')
        .and_then(|h| h.strip_suffix(']'))
        .unwrap_or(hostname);
    let path = url.path().get(1..).unwrap_or("");
    // `decodeURI(pathname)` keeps escapes of reserved characters, which
    // `decodeURIComponent` would not: refused rather than read differently.
    if path.contains('%') {
        return Err(refused());
    }
    Ok(UrlParts {
        user: decode(url.username())?,
        password: decode(url.password().unwrap_or(""))?,
        host: decode(hostname)?,
        port: url.port().map(|p| p.to_string()).unwrap_or_default(),
        database: (!path.is_empty()).then(|| path.to_owned()),
    })
}

/// A URL without its password, for messages.
fn redact(text: &str) -> String {
    match url::Url::parse(text) {
        Ok(mut url) if url.password().is_some() => {
            let _ = url.set_password(Some("*****"));
            url.to_string()
        }
        _ => text.to_owned(),
    }
}

fn unreachable_message(error: &QueryError) -> Thrown {
    match error {
        QueryError::Unsupported(what) => refuse(what.clone()),
        other => refuse(format!(
            "a database that cannot be reached at startup ({other}): @nestjs/typeorm would log the error with its stack and retry (`retryAttempts`, `retryDelay`)"
        )),
    }
}

impl DataSource {
    /// `new DataSource(options).initialize()` with the postgres driver.
    fn initialize(options: &Value, metadata: &Metadata) -> Result<DataSource, Thrown> {
        let Settings {
            config,
            database_known,
            entities: names,
            migrations,
        } = settings(options)?;
        // `buildMetadatas()`: each listed class once, in the order listed.
        let mut entities: Vec<Arc<Entity>> = Vec::new();
        for name in &names {
            let Some(entity) = metadata.find(name) else {
                return Err(refuse(format!(
                    "the entity class `{name}`, which the build did not read"
                )));
            };
            if !entities.iter().any(|e| e.name == entity.name) {
                entities.push(Arc::clone(entity));
            }
        }
        for entity in &entities {
            for relation in &entity.relations {
                if !entities.iter().any(|e| e.name == relation.target) {
                    return Err(refuse(format!(
                        "the relation `{}.{}` to `{}`, which `entities` does not list (TypeORM fails to build its metadata)",
                        entity.name, relation.property, relation.target
                    )));
                }
            }
        }
        let uuid = entities.iter().any(|e| e.columns.iter().any(|c| c.uuid));
        let legacy = metadata.legacy;
        let pool = Pool::new(config);
        let startup = {
            let pool = Arc::clone(&pool);
            async move {
                // `createPool()`: one `pool.connect()`, released at once.
                let connection = pool.connect().await?;
                pool.release(connection, false);
                // `connect()`'s query runner.
                let mut connection = pool.connect().await?;
                let mut statements = vec!["SELECT version()"];
                if !database_known {
                    statements.push("SELECT * FROM current_database()");
                }
                statements.push("SELECT * FROM current_schema()");
                let mut schema = String::new();
                for statement in statements {
                    match connection.simple(statement).await {
                        Ok(results) => {
                            if let Some(Some(bytes)) = results
                                .first()
                                .and_then(|r| r.rows.first())
                                .and_then(|row| row.first())
                            {
                                schema = String::from_utf8_lossy(bytes).into_owned();
                            }
                        }
                        Err(error) => {
                            let broken = matches!(error, QueryError::Io(_));
                            pool.release(connection, broken);
                            return Err(error);
                        }
                    }
                }
                pool.release(connection, false);
                // `afterConnect()`: the extensions the entities' columns need (a failure
                // is a warning TypeORM's logger prints only with `logging`).
                let mut connection = pool.connect().await?;
                if uuid
                    && let Err(QueryError::Io(message)) = connection
                        .simple("CREATE EXTENSION IF NOT EXISTS \"uuid-ossp\"")
                        .await
                {
                    pool.release(connection, true);
                    return Err(QueryError::Io(message));
                }
                pool.release(connection, false);
                // `runMigrations()` (`migrationsRun`).
                if let Some(migrations) = &migrations {
                    migrate::run(&pool, &schema, legacy, migrations)
                        .await
                        .map_err(|error| match error {
                            QueryError::Db(error) => QueryError::Unsupported(format!(
                                "a migration that failed ({}): @nestjs/typeorm would log the error with its stack and retry (`retryAttempts`, `retryDelay`)",
                                error.message()
                            )),
                            other => other,
                        })?;
                }
                Ok::<(), QueryError>(())
            }
        };
        io::block_on(startup).map_err(|error| unreachable_message(&error))?;
        Ok(DataSource {
            pool,
            entities,
            legacy: metadata.legacy,
        })
    }

    /// Calls by name from translated code.
    pub fn dispatch(instance: &Instance, method: &str, args: Vec<Value>) -> Option<Outcome> {
        let this = di::cast::<DataSource>(instance);
        if let Err(refused) = super::refuse_functions(method, &args) {
            return Some(Err(refused));
        }
        Some(match method {
            "query" => this.query(di::arg(&args, 0), di::arg(&args, 1)),
            _ => return None,
        })
    }

    /// `dataSource.query(sql, parameters)`: node-pg prepares the parameters when it
    /// sends the query, after TypeORM's own `await`s; here one microtask after the call
    /// (docs/diagnostics.md#known-differences).
    pub fn query(&self, sql: Value, parameters: Value) -> Outcome {
        let Value::String(text) = sql else {
            return Err(refuse("a query that is no string"));
        };
        let text = text.to_string_lossy();
        if !matches!(parameters, Value::Undefined | Value::Null | Value::Array(_)) {
            return Err(refuse(
                "query parameters that are no array (TypeORM throws `NamedPlaceholdersNotSupportedError`)",
            ));
        }
        let pool = Arc::clone(&self.pool);
        Ok(js::async_fn(async move {
            js::await_value(Value::Undefined).await?;
            let params = match &parameters {
                Value::Array(items) => {
                    let items = items.borrow().clone();
                    Some(
                        items
                            .iter()
                            .map(pg::types::prepare)
                            .collect::<Result<Vec<_>, Thrown>>()?,
                    )
                }
                _ => None,
            };
            js::await_value(run(pool, text, params)).await
        }))
    }

    /// `dataSource.destroy()`: `pool.end()`.
    fn destroy(&self) -> Value {
        let promise = Promise::pending();
        let settle = Arc::clone(&promise);
        let pool = Arc::clone(&self.pool);
        io::spawn(async move { pool.end().await }, move |()| {
            settle.settle(Ok(Value::Undefined));
        });
        Value::Promise(promise)
    }
}

/// The `<Entity>Repository` provider of `TypeOrmModule.forFeature([Entity])`
/// (`dataSource.getRepository(Entity)`): dependency 0 is the data source.
pub fn repository(entity: &'static str) -> Factory {
    Factory::new(move |deps: &[Injected]| {
        let source = match deps.first() {
            Some(Injected::Object { instance, .. }) => {
                Arc::clone(instance).downcast::<DataSource>().map_err(|_| {
                    refuse("a TypeORM repository whose data source is not TypeORM's")
                })?
            }
            _ => return Err(refuse("a TypeORM repository without its data source")),
        };
        let Some(metadata) = source.entities.iter().find(|e| e.name == entity) else {
            return Err(refuse(format!(
                "a repository of `{entity}`, which the data source's `entities` does not list (TypeORM throws `EntityMetadataNotFoundError`)"
            )));
        };
        Ok(Arc::new(Repository {
            pool: Arc::clone(&source.pool),
            entity: Arc::clone(metadata),
            entities: Arc::new(source.entities.clone()),
            legacy: source.legacy,
        }) as Instance)
    })
    .dispatch(Repository::dispatch)
}

/// `Repository<Entity>`: its find and write methods.
pub struct Repository {
    pool: Arc<Pool>,
    entity: Arc<Entity>,
    /// Every entity of the data source (the targets of joined relations).
    entities: Arc<Vec<Arc<Entity>>>,
    legacy: bool,
}

/// What a find method resolves to.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Shape {
    Many,
    One,
    /// `findOneOrFail`/`findOneByOrFail`: an `EntityNotFoundError` instead of `null`.
    OneOrFail,
}

/// A promise rejected with `thrown` (every method is `async` in TypeORM).
fn rejected(thrown: Thrown) -> Value {
    js::async_fn(async move { Err(thrown) })
}

impl Repository {
    /// Calls by name from translated code.
    pub fn dispatch(instance: &Instance, method: &str, args: Vec<Value>) -> Option<Outcome> {
        let this = di::cast::<Repository>(instance);
        if !["create", "merge"].contains(&method)
            && let Err(refused) = super::refuse_functions(method, &args)
        {
            return Some(Err(refused));
        }
        let first = di::arg(&args, 0);
        let by = |where_: Value| Value::object(vec![("where", where_)]);
        let (pool, entity) = (&this.pool, &this.entity);
        match method {
            "create" => return Some(persist::create(entity, &first)),
            "merge" => return Some(persist::merge(entity, &args)),
            "save" => {
                return Some(Ok(persist::save(
                    pool,
                    entity,
                    this.legacy,
                    first,
                    di::arg(&args, 1),
                )));
            }
            "insert" => return Some(Ok(persist::insert(pool, entity, first))),
            "update" => {
                return Some(Ok(persist::update(
                    pool,
                    entity,
                    this.legacy,
                    first,
                    di::arg(&args, 1),
                )));
            }
            "delete" => return Some(Ok(persist::delete(pool, entity, this.legacy, first))),
            "createQueryBuilder" => {
                return Some(qb::start(
                    pool,
                    entity,
                    &this.entities,
                    this.legacy,
                    first,
                    di::arg(&args, 1),
                ));
            }
            _ => {}
        }
        Some(Ok(match method {
            "find" => this.find(first, Execute::Entities, Shape::Many),
            "findBy" => this.find(by(first), Execute::Entities, Shape::Many),
            "findOne" => this.find_one(first.clone(), first, Shape::One),
            "findOneBy" => this.find(by(first.clone()), Execute::Entities, Shape::One),
            "findOneOrFail" => this.find_one(first.clone(), first, Shape::OneOrFail),
            "findOneByOrFail" => this.find_with(
                by(first.clone()),
                first,
                Execute::Entities,
                Shape::OneOrFail,
            ),
            "count" => this.find(first, Execute::Count, Shape::Many),
            "countBy" => this.find(by(first), Execute::Count, Shape::Many),
            "exists" => this.find(first, Execute::Exists, Shape::Many),
            "existsBy" => this.find(by(first), Execute::Exists, Shape::Many),
            _ => return None,
        }))
    }

    /// `findOne(options)`: `options.where` is required.
    fn find_one(&self, options: Value, criteria: Value, shape: Shape) -> Value {
        let where_ = match &options {
            Value::Undefined | Value::Null => {
                return rejected(Thrown::exact_error(format!(
                    "TypeError: Cannot read properties of {} (reading 'where')",
                    if matches!(options, Value::Null) {
                        "null"
                    } else {
                        "undefined"
                    }
                )));
            }
            _ => match js::get(&options, "where") {
                Ok(value) => value,
                Err(thrown) => return rejected(thrown),
            },
        };
        if !where_.truthy() {
            return rejected(Thrown::exact_error(
                "Error: You must provide selection conditions in order to find a single row.",
            ));
        }
        self.find_with(options, criteria, Execute::Entities, shape)
    }

    fn find(&self, options: Value, execute: Execute, shape: Shape) -> Value {
        self.find_with(options, Value::Undefined, execute, shape)
    }

    /// The statement of one find call, run; `criteria` is what an `EntityNotFoundError`
    /// names.
    fn find_with(&self, options: Value, criteria: Value, execute: Execute, shape: Shape) -> Value {
        let take_one = shape != Shape::Many;
        let statement =
            match find::statement(&self.entity, self.legacy, &options, execute, take_one) {
                Ok(statement) => statement,
                Err(thrown) => return rejected(thrown),
            };
        let find::Statement {
            text,
            params,
            selections,
        } = statement;
        let pool = Arc::clone(&self.pool);
        let entity = Arc::clone(&self.entity);
        js::async_fn(async move {
            js::await_value(Value::Undefined).await?;
            let params = params
                .iter()
                .map(pg::types::prepare)
                .collect::<Result<Vec<_>, Thrown>>()?;
            let map = move |results: &[Results]| -> Outcome {
                let [result] = results else {
                    return Err(refuse("a find statement with several results"));
                };
                match execute {
                    Execute::Count => {
                        let cnt = match result.rows.first().and_then(|row| row.first()) {
                            Some(Some(bytes)) => pg::types::parse(result.fields[0].1, bytes)?,
                            _ => Value::Null,
                        };
                        if !cnt.truthy() {
                            return Ok(Value::Number(0.0));
                        }
                        js::parse_int(&cnt, false)
                    }
                    Execute::Exists => Ok(Value::Bool(!result.rows.is_empty())),
                    Execute::Entities => {
                        let entities = entity::hydrate(&entity, selections.as_deref(), result)?;
                        match shape {
                            Shape::Many => Ok(Value::array(entities)),
                            Shape::One => Ok(entities.into_iter().next().unwrap_or(Value::Null)),
                            Shape::OneOrFail => match entities.into_iter().next() {
                                Some(found) => Ok(found),
                                None => Err(Thrown::exact_error(format!(
                                    "EntityNotFoundError: Could not find any entity of type \"{}\" matching: {}",
                                    entity.name,
                                    find::criteria_text(&criteria)?
                                ))
                                .unprintable(
                                    "its own properties (`entityClass`, `criteria`) are not reproduced",
                                )),
                            },
                        }
                    }
                }
            };
            js::await_value(run_with(pool, text, Some(params), map)).await
        })
    }
}

/// One query on a pooled connection, as a promise of what TypeORM returns.
fn run(pool: Arc<Pool>, text: String, params: Option<Vec<pg::Param>>) -> Value {
    run_with(pool, text, params, raw)
}

/// One query on a pooled connection; `map` makes the promise's value of node-pg's
/// result(s).
fn run_with(
    pool: Arc<Pool>,
    text: String,
    params: Option<Vec<pg::Param>>,
    map: impl FnOnce(&[Results]) -> Outcome + Send + 'static,
) -> Value {
    // node-pg's `requiresPreparation()`: text and at least one value.
    let simple = text.is_empty() || params.as_ref().is_none_or(Vec::is_empty);
    let promise = Promise::pending();
    let settle = Arc::clone(&promise);
    io::spawn(
        async move {
            let mut connection = pool.connect().await?;
            let result = if simple {
                connection.simple(&text).await
            } else {
                connection
                    .extended(&text, params.as_deref().unwrap_or_default())
                    .await
            };
            let broken = matches!(result, Err(QueryError::Io(_)));
            pool.release(connection, broken);
            result
        },
        move |result: Result<Vec<Results>, QueryError>| {
            settle.settle(
                result
                    .map_err(query_failed)
                    .and_then(|results| map(&results)),
            );
        },
    );
    Value::Promise(promise)
}

/// TypeORM's `new QueryFailedError(query, parameters, driverError)`.
fn query_failed(error: QueryError) -> Thrown {
    match error {
        QueryError::Db(error) => {
            // `driverError.toString()` is `error: <message>`.
            let mut message = error.message().to_owned();
            if let Some(rest) = message.strip_prefix("Error: ") {
                message = rest.to_owned();
            }
            if let Some(rest) = message.strip_prefix("Request") {
                message = rest.to_owned();
            }
            let text = if message.is_empty() {
                "QueryFailedError".to_owned()
            } else {
                format!("QueryFailedError: {message}")
            };
            Thrown::exact_error(text).unprintable(
                "its own properties (`query`, `parameters`, `driverError` and the server's fields) are not reproduced",
            )
        }
        QueryError::Io(message) => refuse(format!(
            "a query whose connection failed ({message}): node-pg's error text is not reproduced"
        )),
        QueryError::Unsupported(what) => refuse(what),
    }
}

/// What `PostgresQueryRunner.query()` returns for node-pg's result(s).
fn raw(results: &[Results]) -> Outcome {
    if results.len() != 1 {
        // node-pg resolves several results as an array, which has no `rows`.
        return Ok(Value::Undefined);
    }
    let result = &results[0];
    let rows = rows(result)?;
    match result.command.as_deref() {
        Some("DELETE" | "UPDATE") => Ok(Value::array(vec![
            rows,
            result.row_count.map_or(Value::Null, Value::Number),
        ])),
        _ => Ok(rows),
    }
}

/// node-pg's `result.rows`: one object per row, its keys the columns' names.
fn rows(result: &Results) -> Outcome {
    let mut rows = Vec::with_capacity(result.rows.len());
    for raw_row in &result.rows {
        let mut row = Object::new();
        for ((name, oid), raw) in result.fields.iter().zip(raw_row) {
            let value = match raw {
                None => Value::Null,
                Some(bytes) => pg::types::parse(*oid, bytes)?,
            };
            row.set(JsString::from(name.as_str()), value);
        }
        rows.push(Value::from_object(row));
    }
    Ok(Value::array(rows))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options(pairs: Vec<(&str, Value)>) -> Value {
        Value::object(pairs)
    }

    #[test]
    fn urls_and_fields_become_node_pg_settings() {
        let _realm = crate::realm::enter();
        let s = settings(&options(vec![
            ("type", Value::str("postgres")),
            (
                "url",
                Value::str("postgres://u%40x:p%3Aw@db.local:6543/app"),
            ),
        ]))
        .unwrap();
        assert_eq!(s.config.user, "u@x");
        assert_eq!(s.config.password.as_deref(), Some("p:w"));
        assert_eq!((s.config.host.as_str(), s.config.port), ("db.local", 6543));
        assert_eq!(s.config.database, "app");
        assert!(s.database_known);
        let s = settings(&options(vec![
            ("type", Value::str("postgres")),
            ("host", Value::str("127.0.0.1")),
            ("port", Value::Number(5433.0)),
            ("username", Value::str("me")),
            ("password", Value::str("pw")),
        ]))
        .unwrap();
        assert_eq!(s.config.database, "me");
        assert!(!s.database_known);
    }

    #[test]
    fn options_that_are_not_reproduced_are_refused() {
        let _realm = crate::realm::enter();
        let refused = |pairs: Vec<(&str, Value)>| match settings(&options(pairs)) {
            Err(Thrown::Unsupported(what)) => what,
            _ => panic!("accepted"),
        };
        assert!(refused(vec![("type", Value::str("mysql"))]).contains("`mysql`"));
        assert!(
            refused(vec![
                ("type", Value::str("postgres")),
                ("ssl", Value::Bool(true))
            ])
            .contains("`ssl`")
        );
        assert!(
            refused(vec![
                ("type", Value::str("postgres")),
                ("synchronize", Value::Bool(true))
            ])
            .contains("`synchronize`")
        );
        assert!(
            refused(vec![
                ("type", Value::str("postgres")),
                ("url", Value::str("postgres://a@b/c?sslmode=require"))
            ])
            .contains("query parameters")
        );
    }
}
