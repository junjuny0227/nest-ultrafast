//! `PrismaClient` of a generated client (prisma-client-js, Prisma 7.10.1) with
//! `@prisma/adapter-pg`, as the translated code reaches it through [`super::call`]:
//!
//! - `super({ adapter: new PrismaPg(options) })` of an application class that extends
//!   `PrismaClient` ([`client`]): the client's data (the generated client's
//!   `config.inlineSchema`, `runtimeDataModel` and `parameterizationSchema`) and the pool
//!   options; nothing connects (Prisma 7 starts its engine on `$connect()` or the first
//!   query, and adapter-pg's `new pg.Pool()` opens no connection);
//! - `$connect()` / `$disconnect()` ([`connect`], [`disconnect`]): no statement; the
//!   pool is created with the first query and ended by `$disconnect()`
//!   (`driverAdapter.dispose()` = `pool.end()`);
//! - `<model>.<action>(args)` ([`query`]): `serializeJsonQuery` of the client's
//!   arguments, `parameterizeQuery`, the compiled plan (cached by the parameterized
//!   request, as `QueryPlanCache`), the plan run on the pool, and the response unpacked
//!   and deserialized (`deserializeJsonObject`) to JavaScript values.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use serde_json::{Map, Value as J, json};

use super::compiler::Compiler;
use super::graph::ParamGraph;
use super::parameterize::parameterize_query;
use super::plan::{self, Failure};
use crate::js::promise::Promise;
use crate::js::{self, JsString, Object, Value};
use crate::pg::{Config, Pool};
use crate::{Outcome, Thrown, io};

/// The actions translated code may call on a model delegate, with the JSON protocol's
/// name of each (`jsActionToProtocolAction`).
pub const ACTIONS: &[(&str, &str)] = &[
    ("findUnique", "findUnique"),
    ("findUniqueOrThrow", "findUniqueOrThrow"),
    ("findFirst", "findFirst"),
    ("findFirstOrThrow", "findFirstOrThrow"),
    ("findMany", "findMany"),
    ("count", "aggregate"),
    ("aggregate", "aggregate"),
    ("groupBy", "groupBy"),
    ("create", "createOne"),
    ("createMany", "createMany"),
    ("createManyAndReturn", "createManyAndReturn"),
    ("update", "updateOne"),
    ("updateMany", "updateMany"),
    ("updateManyAndReturn", "updateManyAndReturn"),
    ("upsert", "upsertOne"),
    ("delete", "deleteOne"),
    ("deleteMany", "deleteMany"),
];

/// node-pg's default pool size.
const MAX: usize = 10;

pub(super) struct Client {
    inline_schema: String,
    /// `runtimeDataModel.models`.
    models: Map<String, J>,
    graph: ParamGraph,
    compiler: OnceLock<Compiler>,
    config: Config,
    max: usize,
    pool: Mutex<Option<Arc<Pool>>>,
    plans: Mutex<HashMap<String, Arc<J>>>,
}

/// The clients by the key the build gave their class (one instance each).
static CLIENTS: Mutex<Vec<(String, Arc<Client>)>> = Mutex::new(Vec::new());

impl Client {
    /// The pool, created by the first statement.
    pub(super) fn pool(&self) -> Arc<Pool> {
        Arc::clone(
            self.pool
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .get_or_insert_with(|| Pool::with_max(self.config.clone(), self.max)),
        )
    }
}

pub(super) fn refuse(what: impl Into<String>) -> Thrown {
    Thrown::unsupported(what.into())
}

pub(super) fn client_of(key: &str) -> Result<Arc<Client>, Thrown> {
    CLIENTS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .find(|(k, _)| k == key)
        .map(|(_, client)| Arc::clone(client))
        .ok_or_else(|| {
            refuse(format!(
                "a Prisma query on `{key}` before its constructor ran"
            ))
        })
}

pub(super) fn string_arg(args: &[Value], index: usize) -> String {
    match args.get(index) {
        Some(Value::String(text)) => text.to_string_lossy(),
        _ => String::new(),
    }
}

/// `prisma.client(key, data, adapterOptions)`: the `super()` of a class that extends
/// `PrismaClient`.
pub fn client(args: Vec<Value>) -> Outcome {
    let key = string_arg(&args, 0);
    let data: J = serde_json::from_str(&string_arg(&args, 1))
        .map_err(|error| refuse(format!("the Prisma client data ({error})")))?;
    let options = args.get(2).cloned().unwrap_or(Value::Undefined);
    let (config, max) = pool_options(&options)?;
    let models = data["runtimeDataModel"]["models"]
        .as_object()
        .cloned()
        .unwrap_or_default();
    // `ParamGraph.deserialize(schema, enumName => { value.name: value.dbName ?? value.name })`.
    let mut enums = HashMap::new();
    if let Some(all) = data["runtimeDataModel"]["enums"].as_object() {
        for (name, spec) in all {
            let values = spec["values"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|value| {
                    let name = value["name"].as_str()?.to_owned();
                    let db = value["dbName"].as_str().unwrap_or(&name).to_owned();
                    Some((name, db))
                })
                .collect();
            enums.insert(name.clone(), values);
        }
    }
    let strings = data["parameterizationSchema"]["strings"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|s| s.as_str().unwrap_or_default().to_owned())
        .collect();
    let graph_text = data["parameterizationSchema"]["graph"]
        .as_str()
        .unwrap_or_default();
    let graph = ParamGraph::new(strings, graph_text, enums).map_err(refuse)?;
    let client = Client {
        inline_schema: data["inlineSchema"].as_str().unwrap_or_default().to_owned(),
        models,
        graph,
        compiler: OnceLock::new(),
        config,
        max,
        pool: Mutex::new(None),
        plans: Mutex::new(HashMap::new()),
    };
    let mut clients = CLIENTS.lock().unwrap_or_else(PoisonError::into_inner);
    if clients.iter().any(|(k, _)| *k == key) {
        return Err(refuse(format!(
            "a second instance of `{key}`: each class that extends `PrismaClient` is supported as one provider"
        )));
    }
    clients.push((key, Arc::new(client)));
    Ok(Value::Undefined)
}

/// `new PrismaPg(options)`: a connection string, or pool options of node-pg.
fn pool_options(options: &Value) -> Result<(Config, usize), Thrown> {
    let text = |key: &str| -> Result<Option<String>, Thrown> {
        match js::get(options, key)? {
            Value::Undefined => Ok(None),
            Value::String(text) => Ok(Some(text.to_string_lossy())),
            _ => Err(refuse(format!(
                "a `{key}` option of `new PrismaPg()` that is no string"
            ))),
        }
    };
    let (url, user, password, host, port, database, max) = match options {
        Value::String(text) => (
            Some(text.to_string_lossy()),
            None,
            None,
            None,
            None,
            None,
            MAX,
        ),
        Value::Object(object) => {
            let names: Vec<String> = object
                .borrow()
                .entries()
                .filter(|(_, value)| !matches!(value, Value::Undefined))
                .map(|(key, _)| key.to_string_lossy())
                .collect();
            const KNOWN: &[&str] = &[
                "connectionString",
                "user",
                "password",
                "host",
                "port",
                "database",
                "max",
            ];
            if let Some(other) = names.iter().find(|n| !KNOWN.contains(&n.as_str())) {
                return Err(refuse(format!(
                    "the `{other}` option of `new PrismaPg()` (only the connection's address, credentials and `max` are reproduced)"
                )));
            }
            let port = match js::get(options, "port")? {
                Value::Undefined => None,
                Value::Number(n) => Some(js::number::to_string(n)),
                Value::String(s) => Some(s.to_string_lossy()),
                _ => {
                    return Err(refuse(
                        "a `port` option of `new PrismaPg()` that is no number",
                    ));
                }
            };
            let max = match js::get(options, "max")? {
                Value::Undefined => MAX,
                Value::Number(n) if n.fract() == 0.0 && (1.0..=10_000.0).contains(&n) => n as usize,
                _ => {
                    return Err(refuse(
                        "a `max` option of `new PrismaPg()` that is no positive integer",
                    ));
                }
            };
            (
                text("connectionString")?,
                text("user")?,
                text("password")?,
                text("host")?,
                port,
                text("database")?,
                max,
            )
        }
        _ => {
            return Err(refuse(
                "`new PrismaPg()` options that are neither a connection string nor an object",
            ));
        }
    };
    let (config, _) =
        crate::packages::typeorm::pg_config(url, user, password, host, port, database)?;
    Ok((config, max))
}

/// `$connect()`: starts the engine, which runs no statement.
pub fn connect(args: Vec<Value>) -> Outcome {
    client_of(&string_arg(&args, 0))?;
    Ok(Value::Promise(Promise::settled(Ok(Value::Undefined))))
}

/// `$disconnect()`: `pool.end()` of the pool the first query created, if any.
pub fn disconnect(args: Vec<Value>) -> Outcome {
    let client = client_of(&string_arg(&args, 0))?;
    let pool = client
        .pool
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take();
    let Some(pool) = pool else {
        return Ok(Value::Promise(Promise::settled(Ok(Value::Undefined))));
    };
    let promise = Promise::pending();
    let settle = Arc::clone(&promise);
    io::spawn(async move { pool.end().await }, move |()| {
        settle.settle(Ok(Value::Undefined));
    });
    Ok(Value::Promise(promise))
}

/// `prisma.query(key, model, action, args)`: `prisma.<model>.<action>(args)`.
pub fn query(args: Vec<Value>) -> Outcome {
    // The serialized query nests as the arguments do; what walks it, and its `drop`,
    // recurse without a check.
    if args.get(3).is_some_and(nests_deeply) {
        crate::stack::segment(|| run_query(args))
    } else {
        run_query(args)
    }
}

/// Whether arrays and objects nest more than 200 levels in `value` (or without end).
fn nests_deeply(value: &Value) -> bool {
    let mut rest = vec![(value.clone(), 0)];
    while let Some((value, depth)) = rest.pop() {
        if depth > 200 {
            return true;
        }
        let mut push = |item: &Value| {
            if item.is_object() {
                rest.push((item.clone(), depth + 1));
            }
        };
        match &value {
            Value::Array(items) => items.borrow().iter().for_each(&mut push),
            Value::Object(object) => object.borrow().entries().for_each(|(_, item)| push(item)),
            _ => {}
        }
    }
    false
}

fn run_query(args: Vec<Value>) -> Outcome {
    let (client, tx) = super::transaction::target(args.first())?;
    let model = string_arg(&args, 1);
    let action = string_arg(&args, 2);
    let user_args = args.get(3).cloned().unwrap_or(Value::Undefined);
    let Some(&(_, protocol)) = ACTIONS.iter().find(|(name, _)| *name == action) else {
        return Err(refuse(format!("the Prisma action `{action}`")));
    };
    if !client.models.contains_key(&model) {
        return Err(refuse(format!("the Prisma model `{model}`")));
    }
    let (query, unpack) = serialize_query(&client, &model, &action, &user_args)?;
    let request = json!({
        "modelName": model,
        "action": protocol,
        "query": query,
    });
    let parameterized = parameterize_query(&request, &client.graph).map_err(refuse)?;
    let key = super::js_json(&parameterized.query);
    // `createMany` and `createManyAndReturn` plans are not cached.
    let cacheable = !matches!(action.as_str(), "createMany" | "createManyAndReturn");
    let plan = {
        let cached = client
            .plans
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&key)
            .filter(|_| cacheable)
            .cloned();
        match cached {
            Some(plan) => plan,
            None => {
                let compiler = client
                    .compiler
                    .get_or_init(|| Compiler::new(&client.inline_schema, None));
                let plan = Arc::new(compiler.compile(&key).map_err(|message| {
                    refuse(format!(
                        "a Prisma query the query compiler rejects (Prisma throws a validation error whose text is not reproduced): {message}"
                    ))
                })?);
                if cacheable {
                    client
                        .plans
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .insert(key, Arc::clone(&plan));
                }
                plan
            }
        }
    };
    let queryable = super::transaction::queryable(&client, tx.as_deref(), Some(&model))?;
    let scope = parameterized.values.into_iter().collect();
    let promise = Promise::pending();
    let settle = Arc::clone(&promise);
    let owner = Arc::clone(&client);
    io::spawn(
        async move { plan::run(&plan, scope, &*queryable).await },
        move |result: Result<J, Failure>| {
            settle.settle(
                result
                    .map_err(|error| failure(&owner, Some(&model), error))
                    .and_then(|data| deserialize(&unpack.apply(data))),
            );
        },
    );
    Ok(Value::Promise(promise))
}

/// `prisma.sql(strings, values)`: `new Sql(strings, values)` (`Prisma.sql\`...\`` and
/// the template of a tagged `$queryRaw`).
pub fn sql(args: Vec<Value>) -> Outcome {
    let strings = string_list(args.first(), "the strings of a Prisma `Sql`")?;
    let values = match args.get(1) {
        Some(Value::Array(items)) => items.borrow().clone(),
        _ => Vec::new(),
    };
    Ok(js::node::sql_value(js::node::SqlState::new(
        &strings, &values,
    )?))
}

/// `Prisma.join(values, separator = ",", prefix = "", suffix = "")`.
pub fn join(args: Vec<Value>) -> Outcome {
    let values = match args.first() {
        Some(Value::Array(items)) => items.borrow().clone(),
        _ => return Err(refuse("`Prisma.join()` of a value that is no array")),
    };
    let text = |index: usize, default: &str| match args.get(index) {
        None | Some(Value::Undefined) => Ok(default.to_owned()),
        Some(Value::String(text)) => Ok(text.to_string_lossy()),
        Some(_) => Err(refuse(
            "a `Prisma.join()` separator, prefix or suffix that is no string",
        )),
    };
    let (separator, prefix, suffix) = (text(1, ",")?, text(2, "")?, text(3, "")?);
    if values.is_empty() {
        return Err(Thrown::exact_error(
            "TypeError: Expected `join([])` to be called with an array of multiple elements, but got an empty array",
        ));
    }
    let mut strings = vec![prefix];
    strings.extend(std::iter::repeat_n(separator, values.len() - 1));
    strings.push(suffix);
    Ok(js::node::sql_value(js::node::SqlState::new(
        &strings, &values,
    )?))
}

/// `Prisma.raw(text)`: `new Sql([text], [])`.
pub fn raw_sql(args: Vec<Value>) -> Outcome {
    match args.first() {
        Some(Value::String(text)) => Ok(js::node::sql_value(js::node::SqlState {
            values: Vec::new(),
            strings: vec![text.to_string_lossy()],
        })),
        _ => Err(refuse("`Prisma.raw()` of a value that is no string")),
    }
}

fn string_list(value: Option<&Value>, what: &str) -> Result<Vec<String>, Thrown> {
    match value {
        Some(Value::Array(items)) => items
            .borrow()
            .iter()
            .map(|item| match item {
                Value::String(text) => Ok(text.to_string_lossy()),
                _ => Err(refuse(format!("{what} that are no strings"))),
            })
            .collect(),
        _ => Err(refuse(format!("{what} that are no list"))),
    }
}

/// `prisma.raw(key, action, sql)`: `$queryRaw` / `$executeRaw` of a `Sql` (a tagged
/// template becomes one first): its `text` and `values`.
pub fn raw(args: Vec<Value>) -> Outcome {
    let (client, tx) = super::transaction::target(args.first())?;
    let action = string_arg(&args, 1);
    let Some(sql) = args.get(2).and_then(js::node::sql_of) else {
        return Err(refuse(format!(
            "`${action}()` of a value that is no `Prisma.sql` (Prisma throws a validation error whose text is not reproduced)"
        )));
    };
    run_raw(client, tx, &action, sql.text(), &sql.values)
}

/// `prisma.rawUnsafe(key, action, text, values)`: `$queryRawUnsafe(text, ...values)` /
/// `$executeRawUnsafe`.
pub fn raw_unsafe(args: Vec<Value>) -> Outcome {
    let (client, tx) = super::transaction::target(args.first())?;
    let action = string_arg(&args, 1);
    let Some(Value::String(text)) = args.get(2) else {
        return Err(refuse(format!(
            "`${action}Unsafe()` of SQL text that is no string"
        )));
    };
    let values = match args.get(3) {
        Some(Value::Array(items)) => items.borrow().clone(),
        _ => Vec::new(),
    };
    run_raw(client, tx, &action, text.to_string_lossy(), &values)
}

/// `serializeRawParameters` then `deserializeRawParameters` of one parameter: the
/// value the plan passes and its argument type.
fn raw_parameter(value: &Value) -> Result<(J, &'static str), Thrown> {
    Ok(match value {
        // `JSON.stringify([undefined])` is `[null]`.
        Value::Undefined | Value::Null => (J::Null, "unknown"),
        Value::Bool(b) => (J::Bool(*b), "unknown"),
        Value::Number(n) if n.is_finite() => (super::js_number(*n), "decimal"),
        Value::Number(_) => (J::Null, "unknown"),
        Value::String(text) => (J::String(text.to_string_lossy()), "string"),
        Value::Array(_) => {
            return Err(refuse(
                "a list as a raw SQL parameter (use `Prisma.join()`)",
            ));
        }
        Value::Object(_) => {
            if let Some(time) = value.date_value() {
                if !time.is_finite() {
                    return Err(refuse(
                        "an invalid Date as a raw SQL parameter (Prisma throws a validation error whose text is not reproduced)",
                    ));
                }
                return Ok((J::String(js::date::iso_string(time)), "datetime"));
            }
            let plain = match value {
                Value::Object(object) => {
                    let object = object.borrow();
                    object.node().is_none() && object.is_plain()
                }
                _ => false,
            };
            if !plain {
                return Err(refuse(
                    "a raw SQL parameter that is no string, number, boolean, null, Date or plain object",
                ));
            }
            // A plain object: its JSON text.
            match js::json::stringify(value) {
                Ok(Some(text)) => (J::String(text.to_string_lossy()), "unknown"),
                _ => return Err(refuse("a raw SQL parameter whose JSON is not reproduced")),
            }
        }
        Value::Promise(_) | Value::Observable(_) => {
            return Err(refuse("a promise or observable as a raw SQL parameter"));
        }
    })
}

/// The raw query as `ClientEngine.request()` runs it: `compileRawQuery()`'s plan (one
/// `query` or `execute` of `rawSql`), then `deserializeRawResult()` of the rows or the
/// count.
fn run_raw(
    client: Arc<Client>,
    tx: Option<Arc<super::transaction::Tx>>,
    action: &str,
    text: String,
    values: &[Value],
) -> Outcome {
    let query = match action {
        "queryRaw" => true,
        "executeRaw" => false,
        _ => return Err(refuse(format!("the Prisma raw action `{action}`"))),
    };
    // `checkAlter`: `ALTER` with parameters throws a plain Error.
    // `/^(\s*alter\s)/i`.
    let rest = text.trim_start_matches(|c: char| c.is_whitespace() || c == '\u{feff}');
    let alter = rest
        .get(..5)
        .is_some_and(|head| head.eq_ignore_ascii_case("alter"))
        && rest[5..]
            .chars()
            .next()
            .is_some_and(|c| c.is_whitespace() || c == '\u{feff}');
    if !query && !values.is_empty() && alter {
        return Err(refuse(
            "`ALTER` with parameters through `$executeRaw` (Prisma throws an Error whose text is not reproduced)",
        ));
    }
    let mut params = Vec::with_capacity(values.len());
    let mut types = Vec::with_capacity(values.len());
    for value in values {
        let (param, scalar) = raw_parameter(value)?;
        params.push(param);
        types.push(json!({ "scalarType": scalar, "arity": "scalar" }));
    }
    let plan = json!({
        "type": if query { "query" } else { "execute" },
        "args": { "type": "rawSql", "sql": text, "args": params, "argTypes": types },
    });
    let queryable = super::transaction::queryable(&client, tx.as_deref(), None)?;
    let promise = Promise::pending();
    let settle = Arc::clone(&promise);
    io::spawn(
        async move { plan::run(&plan, HashMap::new(), &*queryable).await },
        move |result: Result<J, Failure>| {
            settle.settle(
                result
                    .map_err(|error| failure(&client, None, error))
                    .and_then(|data| {
                        if query {
                            deserialize_raw(&data)
                        } else {
                            Ok(Value::Number(data.as_f64().unwrap_or(0.0)))
                        }
                    }),
            );
        },
    );
    Ok(Value::Promise(promise))
}

/// `deserializeRawResult(response)`: one object per row, every column first `null`,
/// each value by its column type.
fn deserialize_raw(response: &J) -> Outcome {
    let columns: Vec<&str> = response["columns"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|c| c.as_str().unwrap_or_default())
        .collect();
    let types: Vec<&str> = response["types"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|t| t.as_str().unwrap_or_default())
        .collect();
    let mut rows = Vec::new();
    for row in response["rows"].as_array().into_iter().flatten() {
        let mut object = Object::new();
        for column in &columns {
            object.set(JsString::from(*column), Value::Null);
        }
        for (i, value) in row.as_array().into_iter().flatten().enumerate() {
            let kind = types.get(i).copied().unwrap_or_default();
            object.set(JsString::from(columns[i]), raw_value(kind, value)?);
        }
        rows.push(Value::from_object(object));
    }
    Ok(Value::array(rows))
}

/// `deserializeValue(type, value)`.
fn raw_value(kind: &str, value: &J) -> Outcome {
    if value.is_null() {
        return Ok(Value::Null);
    }
    let text = || value.as_str().unwrap_or_default();
    Ok(match kind {
        "bigint" => {
            return Err(refuse(
                "a raw SQL bigint column (Prisma returns a JavaScript bigint, which is not supported: returning one answers 500 as `JSON.stringify` does)",
            ));
        }
        "bytes" => match super::records::bytes_of(value) {
            Some(bytes) => js::node::uint8_array(bytes),
            None => return Err(refuse("a raw SQL bytea value that is no byte list")),
        },
        "decimal" => js::node::decimal(text())
            .ok_or_else(|| refuse(format!("the raw SQL numeric value {:?}", text())))?,
        "datetime" | "date" => Value::date(js::date::parse_value(text()).unwrap_or(f64::NAN)),
        "time" => Value::date(
            js::date::parse_value(&format!("1970-01-01T{}Z", text())).unwrap_or(f64::NAN),
        ),
        _ => match value {
            J::Object(map) if map.contains_key(super::plan::RAW_JSON) => {
                let source = map[super::plan::RAW_JSON].as_str().unwrap_or_default();
                js::json::parse(&JsString::from(source))
                    .map_err(|_| refuse("a json column that is no JSON text"))?
            }
            other => deserialize(other)?,
        },
    })
}

/// The version the generated client reports (`clientVersion`).
pub(super) const CLIENT_VERSION: &str = "7.10.1";

/// The error the client throws for a failed plan of a query on `model`.
pub(super) fn failure(client: &Client, model: Option<&str>, failure: Failure) -> Thrown {
    match failure {
        // `PrismaClientKnownRequestError`: `code`, `meta`, `clientVersion` and `name`
        // are reproduced; its message names the call site (`Invalid
        // \`prisma.user.update()\` invocation`), which is not, so reading or printing
        // it is refused.
        Failure::Known {
            code,
            message,
            meta,
        } => {
            let meta = error_meta(client, model, &code, meta);
            known_error(&code, &message, meta)
        }
        Failure::Database(error) => refuse(format!(
            "the database error `{error}` under Prisma (adapter-pg's error mapping is not reproduced)"
        )),
        Failure::Unsupported(what) => refuse(what),
        Failure::Other(message) => refuse(format!("the Prisma interpreter error `{message}`")),
    }
}

/// A `PrismaClientKnownRequestError`: `code`, `meta`, `clientVersion` and `name` are
/// reproduced; its message names the call site (`Invalid \`prisma.user.update()\`
/// invocation`) or a time, which are not, so reading or printing it is refused.
pub(super) fn known_error(code: &str, message: &str, meta: Value) -> Thrown {
    let fields = Value::object(vec![
        ("code", Value::str(code)),
        ("meta", meta),
        ("clientVersion", Value::str(CLIENT_VERSION)),
        ("name", Value::str("PrismaClientKnownRequestError")),
    ]);
    Thrown::error(format!("PrismaClientKnownRequestError: {message}"))
        .unprintable("the message of a Prisma error names the call site")
        .with_fields("PrismaClientKnownRequestError", fields)
}

/// `RequestHandler.resolveErrorMeta(meta, code, modelName)`: `modelName` first, or
/// for P2002 with the table a driver error names, the model of that table last (the
/// `table` key dropped).
fn error_meta(client: &Client, model: Option<&str>, code: &str, meta: J) -> Value {
    let mut entries: Vec<(String, J)> = match meta {
        J::Object(map) => map.into_iter().collect(),
        _ => Vec::new(),
    };
    let table = entries
        .iter()
        .find(|(k, _)| k == "table")
        .and_then(|(_, v)| v.as_str().map(str::to_owned));
    let mut out: Vec<(String, J)> = Vec::new();
    match (code, table) {
        ("P2002", Some(table)) => {
            entries.retain(|(k, _)| k != "table");
            // `modelNameForTable`: the one model whose database name is the table.
            let name = table.rsplit_once('.').map_or(table.as_str(), |(_, n)| n);
            let candidates: Vec<&String> = client
                .models
                .iter()
                .filter(|(m, spec)| spec["dbName"].as_str().unwrap_or(m) == name)
                .map(|(m, _)| m)
                .collect();
            let found = (candidates.len() == 1).then(|| candidates[0].clone());
            let existing = entries
                .iter()
                .find(|(k, _)| k == "modelName")
                .and_then(|(_, v)| v.as_str().map(str::to_owned));
            out.extend(entries.into_iter().filter(|(k, _)| k != "modelName"));
            if let Some(name) = found.or(existing).or(model.map(str::to_owned)) {
                out.push(("modelName".into(), J::String(name)));
            }
        }
        _ => {
            if let Some(model) = model {
                // `{ modelName, ...meta }`: the key first, a value of `meta` winning.
                let value = entries
                    .iter()
                    .find(|(k, _)| k == "modelName")
                    .map_or_else(|| J::String(model.to_owned()), |(_, v)| v.clone());
                out.push(("modelName".into(), value));
                out.extend(entries.into_iter().filter(|(k, _)| k != "modelName"));
            } else {
                out.extend(entries);
            }
        }
    }
    let mut object = Object::new();
    for (key, value) in out {
        object.set(JsString::from(key.as_str()), meta_value(&value));
    }
    Value::from_object(object)
}

/// A value of an error's `meta` as JavaScript: the `DriverAdapterError` adapter-pg
/// threw (an `Error` whose own enumerable properties are `name` and `cause`, its
/// `message` the cause's or its kind) and `undefined` where the client left one.
fn meta_value(value: &J) -> Value {
    match value {
        J::Object(map) if map.contains_key(super::plan::UNDEFINED) => Value::Undefined,
        J::Object(map) if map.contains_key(super::plan::ADAPTER_ERROR) => {
            let cause = &map[super::plan::ADAPTER_ERROR];
            let message = cause["message"]
                .as_str()
                .or(cause["kind"].as_str())
                .unwrap_or_default()
                .to_owned();
            let fields = Value::object(vec![
                ("name", Value::str("DriverAdapterError")),
                ("cause", meta_value(cause)),
            ]);
            let thrown = Thrown::exact_error(format!("DriverAdapterError: {message}"))
                .unprintable("a DriverAdapterError prints its stack and cause")
                .with_fields("DriverAdapterError", fields);
            Value::from_object(Object::caught(Arc::new(thrown)))
        }
        J::Object(map) => {
            let mut object = Object::new();
            for (key, item) in map {
                object.set(JsString::from(key.as_str()), meta_value(item));
            }
            Value::from_object(object)
        }
        J::Array(items) => Value::array(items.iter().map(meta_value).collect()),
        J::Null => Value::Null,
        J::Bool(b) => Value::Bool(*b),
        J::Number(n) => Value::Number(n.as_f64().unwrap_or(f64::NAN)),
        J::String(text) => Value::str(text),
    }
}

/// How the client unpacks the response of an action (the `unpacker` of `count`,
/// `aggregate` and `groupBy`).
#[derive(Clone, Copy)]
enum Unpack {
    None,
    /// `count()`: `data._count._all`.
    CountAll,
    /// `count({ select })`: `data._count`.
    CountSelect,
    /// `aggregate({ _count: true })`: `data._count = data._count._all`.
    AggregateCount,
    /// `groupBy({ _count: true })`: the same for every row.
    GroupByCount,
}

impl Unpack {
    fn apply(self, data: J) -> J {
        let all = |mut row: J| {
            if let Some(object) = row.as_object_mut() {
                let count = object
                    .get("_count")
                    .map(|count| count["_all"].clone())
                    .unwrap_or(J::Null);
                object.insert("_count".into(), count);
            }
            row
        };
        match self {
            Unpack::None => data,
            Unpack::CountAll => data["_count"]["_all"].clone(),
            Unpack::CountSelect => data["_count"].clone(),
            Unpack::AggregateCount => all(data),
            Unpack::GroupByCount => match data {
                J::Array(rows) => J::Array(rows.into_iter().map(all).collect()),
                other => other,
            },
        }
    }
}

/// The own entries of a plain object (`Object.entries`), or a refusal.
fn plain_entries(value: &Value, what: &str) -> Result<Vec<(String, Value)>, Thrown> {
    match value {
        Value::Object(object) if object.borrow().is_plain() => Ok(object
            .borrow()
            .entries()
            .map(|(key, value)| (key.to_string_lossy(), value.clone()))
            .collect()),
        _ => Err(refuse(format!("{what} that is no plain object"))),
    }
}

const AGGREGATES: &[&str] = &["_avg", "_count", "_sum", "_min", "_max"];

/// `serializeJsonQuery()`'s `query` (`{ arguments, selection }`) after the action's
/// `argsMapper` (`count`, `aggregate` and `groupBy` desugar their arguments into a
/// `select`), with the unpacker of the action.
fn serialize_query(
    client: &Client,
    model: &str,
    action: &str,
    args: &Value,
) -> Result<(J, Unpack), Thrown> {
    let mut entries: Vec<(String, Value)> = match args {
        Value::Undefined => Vec::new(),
        _ => plain_entries(args, "Prisma query arguments")?,
    };
    let get = |entries: &[(String, Value)], name: &str| {
        entries
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.clone())
    };
    let mut unpack = Unpack::None;
    if action == "count" {
        if let Some((key, _)) = entries
            .iter()
            .find(|(k, _)| AGGREGATES.contains(&k.as_str()))
        {
            return Err(refuse(format!("`{key}` in `count()` arguments")));
        }
        // `count`'s `desugarUserArgs`: `select` becomes `_count`, else `_count: { _all: true }`.
        let select = get(&entries, "select");
        entries.retain(|(k, _)| k != "select");
        match select {
            Some(select @ Value::Object(_)) => {
                entries.push(("_count".into(), select));
                unpack = Unpack::CountSelect;
            }
            Some(Value::Array(_) | Value::Null) => {
                return Err(refuse("`count({ select })` with a list or null"));
            }
            _ => {
                entries.push((
                    "_count".into(),
                    Value::object(vec![("_all", Value::Bool(true))]),
                ));
                unpack = Unpack::CountAll;
            }
        }
    }
    if matches!(action, "count" | "aggregate" | "groupBy") {
        // `aggregate`'s `desugarUserArgs` (`groupBy` reuses it): a boolean `_count` is
        // `{ _all: _count }`; every aggregate is re-wrapped into `select`.
        if let Some((_, count)) = entries.iter_mut().find(|(k, _)| k == "_count")
            && let Value::Bool(b) = count
        {
            let all = *b;
            *count = Value::object(vec![("_all", Value::Bool(all))]);
            if action != "count" {
                unpack = if action == "groupBy" {
                    Unpack::GroupByCount
                } else {
                    Unpack::AggregateCount
                };
            }
        }
        if entries.iter().any(|(k, _)| k == "select") {
            return Err(refuse(format!(
                "`select` in `{action}()` arguments (Prisma throws a validation error whose text is not reproduced)"
            )));
        }
        let mut select = Object::new();
        let mut rest = Vec::new();
        for (key, value) in entries {
            if AGGREGATES.contains(&key.as_str()) {
                select.set(
                    JsString::from(key.as_str()),
                    Value::object(vec![("select", value)]),
                );
            } else {
                rest.push((key, value));
            }
        }
        if action == "groupBy" {
            match get(&rest, "by") {
                Some(Value::Array(keys)) => {
                    for key in keys.borrow().iter() {
                        if let Value::String(key) = key {
                            select.set(key.clone(), Value::Bool(true));
                        }
                    }
                }
                Some(Value::String(key)) => select.set(key, Value::Bool(true)),
                _ => {}
            }
        }
        entries = vec![("select".to_owned(), Value::from_object(select))];
        entries.extend(rest);
    }
    let query = field_selection(client, Some(model), &entries)?;
    Ok((query, unpack))
}

/// `serializeFieldSelection({ select, include, ...args }, context)`: `model` is the
/// context's model (`None` below a field that is no relation, as `_count`).
fn field_selection(
    client: &Client,
    model: Option<&str>,
    entries: &[(String, Value)],
) -> Result<J, Thrown> {
    let get = |name: &str| {
        entries
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.clone())
            .unwrap_or(Value::Undefined)
    };
    let (select, include, omit) = (get("select"), get("include"), get("omit"));
    let mut arguments = Map::new();
    for (key, value) in entries {
        if matches!(key.as_str(), "select" | "include" | "omit") {
            continue;
        }
        if key == "$type" && value.truthy() {
            return Err(refuse("Prisma query arguments with a `$type` key"));
        }
        put_argument(&mut arguments, key, value)?;
    }
    let selection = if select.truthy() {
        if include.truthy() || omit.truthy() {
            return Err(refuse(
                "`select` beside `include` or `omit` (Prisma throws a validation error whose text is not reproduced)",
            ));
        }
        explicit_selection(client, model, &select)?
    } else {
        implicit_selection(client, model, &include, &omit)?
    };
    Ok(json!({ "arguments": arguments, "selection": selection }))
}

/// The field `name` of `model` in the runtime data model.
fn field<'a>(client: &'a Client, model: Option<&str>, name: &str) -> Option<&'a J> {
    client.models.get(model?)?["fields"]
        .as_array()?
        .iter()
        .find(|f| f["name"].as_str() == Some(name))
}

/// The model a relation field points to (`nestSelection`).
fn nested_model<'a>(client: &'a Client, model: Option<&str>, name: &str) -> Option<&'a str> {
    let field = field(client, model, name)?;
    (field["kind"] == "object")
        .then(|| field["type"].as_str())
        .flatten()
}

/// `serializeFieldSelection(value)` of a nested selection value (an object).
fn nested_selection(
    client: &Client,
    model: Option<&str>,
    key: &str,
    value: &Value,
) -> Result<J, Thrown> {
    let entries = plain_entries(
        value,
        &format!("a Prisma selection of `{key}` that is neither `true`, `false` nor an object"),
    )?;
    field_selection(client, nested_model(client, model, key), &entries)
}

/// `createExplicitSelection(select, context)`.
fn explicit_selection(client: &Client, model: Option<&str>, select: &Value) -> Result<J, Thrown> {
    let mut selection = Map::new();
    for (key, value) in plain_entries(select, "a Prisma `select`")? {
        let relation = field(client, model, &key).is_some_and(|f| f["kind"] == "object");
        let entry = match &value {
            Value::Bool(false) | Value::Undefined => J::Bool(false),
            Value::Bool(true) if relation => {
                field_selection(client, nested_model(client, model, &key), &[])?
            }
            Value::Bool(true) => J::Bool(true),
            _ => nested_selection(client, model, &key, &value)?,
        };
        selection.insert(key, entry);
    }
    Ok(J::Object(selection))
}

/// `createImplicitSelection(context, include, omit)`.
fn implicit_selection(
    client: &Client,
    model: Option<&str>,
    include: &Value,
    omit: &Value,
) -> Result<J, Thrown> {
    let mut selection = Map::new();
    if model.is_some_and(|m| client.models.contains_key(m)) {
        selection.insert("$composites".into(), J::Bool(true));
        selection.insert("$scalars".into(), J::Bool(true));
    }
    if include.truthy() {
        // `addIncludedRelations`.
        for (key, value) in plain_entries(include, "a Prisma `include`")? {
            let field = field(client, model, &key);
            let entry = match &value {
                Value::Bool(false) | Value::Undefined => J::Bool(false),
                _ if field.is_some_and(|f| f["kind"] != "object") => {
                    return Err(refuse(format!(
                        "`include` of the scalar field `{key}` (Prisma throws a validation error whose text is not reproduced)"
                    )));
                }
                Value::Bool(true) if field.is_some() => {
                    field_selection(client, nested_model(client, model, &key), &[])?
                }
                Value::Bool(true) => J::Bool(true),
                _ => nested_selection(client, model, &key, &value)?,
            };
            selection.insert(key, entry);
        }
    }
    if omit.truthy() {
        // `omitFields` (no global omit: the client takes no options).
        for (key, value) in plain_entries(omit, "a Prisma `omit`")? {
            selection.insert(key, J::Bool(!value.truthy()));
        }
    }
    Ok(J::Object(selection))
}

/// `serializeArgumentsObject()`'s entry: `undefined` is left out.
fn put_argument(object: &mut Map<String, J>, key: &str, value: &Value) -> Result<(), Thrown> {
    if !matches!(value, Value::Undefined) {
        object.insert(key.to_owned(), argument(value)?);
    }
    Ok(())
}

/// `serializeArgumentsValue()` of the values translated code can make.
fn argument(value: &Value) -> Result<J, Thrown> {
    argument_at(value, 0)
}

/// (Prisma's client recurses too. What walks the serialized query after this recurses
/// without a check, so the levels are counted.)
fn argument_at(value: &Value, depth: usize) -> Result<J, Thrown> {
    if depth >= crate::stack::LEVELS {
        return Err(crate::stack::overflow());
    }
    match value {
        Value::Null => Ok(J::Null),
        Value::Bool(b) => Ok(J::Bool(*b)),
        Value::Number(n) if n.is_finite() => Ok(super::js_number(*n)),
        Value::Number(_) => Err(refuse(
            "NaN or an infinite number in Prisma query arguments (Prisma's validation error text is not reproduced)",
        )),
        Value::String(text) => Ok(J::String(text.to_string_lossy())),
        Value::Array(items) => {
            let items: Vec<Value> = items.borrow().clone();
            items
                .iter()
                .map(|item| match item {
                    Value::Undefined => Err(refuse(
                        "`undefined` in a list in Prisma query arguments (Prisma's validation error text is not reproduced)",
                    )),
                    item => crate::stack::room(|| argument_at(item, depth + 1)),
                })
                .collect::<Result<Vec<_>, _>>()
                .map(J::Array)
        }
        Value::Object(object) => {
            if let Some(time) = value.date_value() {
                if !time.is_finite() {
                    return Err(refuse(
                        "an invalid Date in Prisma query arguments (Prisma's validation error text is not reproduced)",
                    ));
                }
                return Ok(json!({ "$type": "DateTime", "value": js::date::iso_string(time) }));
            }
            let entries: Vec<(String, Value)> = {
                let object = object.borrow();
                if !object.is_plain() {
                    return Err(refuse(
                        "an object in Prisma query arguments that is no plain object or Date",
                    ));
                }
                object
                    .entries()
                    .map(|(key, value)| (key.to_string_lossy(), value.clone()))
                    .collect()
            };
            if entries.iter().any(|(k, v)| k == "$type" && v.truthy()) {
                return Err(refuse(
                    "an object with a `$type` key in Prisma query arguments",
                ));
            }
            let mut out = Map::new();
            for (key, value) in &entries {
                if !matches!(value, Value::Undefined) {
                    out.insert(
                        key.clone(),
                        crate::stack::room(|| argument_at(value, depth + 1))?,
                    );
                }
            }
            Ok(J::Object(out))
        }
        Value::Undefined | Value::Promise(_) | Value::Observable(_) => Err(refuse(
            "a value in Prisma query arguments that is no JSON value or Date",
        )),
    }
}

/// `deserializeJsonObject()`: the response's tagged values as JavaScript values.
fn deserialize(value: &J) -> Outcome {
    Ok(match value {
        J::Null => Value::Null,
        J::Bool(b) => Value::Bool(*b),
        J::Number(n) => Value::Number(n.as_f64().unwrap_or(f64::NAN)),
        J::String(text) => Value::str(text),
        J::Array(items) => Value::array(items.iter().map(deserialize).collect::<Result<_, _>>()?),
        J::Object(object) => match (object.get("$type").and_then(J::as_str), object.get("value")) {
            (Some("DateTime"), Some(J::String(text))) => Value::date(js::date::parse_value(text)?),
            (Some("Json"), Some(J::String(text))) => {
                js::json::parse(&JsString::from(text.as_str()))
                    .map_err(|_| refuse("a Json value Prisma returns that is no JSON text"))?
            }
            (Some("Enum"), Some(J::String(text))) => Value::str(text),
            // `new Decimal(value)`: decimal.js of the column's text.
            (Some("Decimal"), Some(value @ (J::String(_) | J::Number(_)))) => {
                let text = match value {
                    J::String(text) => text.clone(),
                    other => super::js_json(other),
                };
                js::node::decimal(&text)
                    .ok_or_else(|| refuse(format!("the Prisma Decimal value {text:?}")))?
            }
            // `new Uint8Array(Buffer.from(value, 'base64'))`.
            (Some("Bytes"), Some(J::String(text))) => {
                use base64::Engine as _;
                js::node::uint8_array(
                    base64::engine::general_purpose::STANDARD
                        .decode(text)
                        .map_err(|_| refuse("a Prisma Bytes value that is no base64"))?,
                )
            }
            // `BigInt(value)`: a primitive the runtime does not have. Its usual fate,
            // `JSON.stringify` throwing in `res.json()`, answers the same 500.
            (Some("BigInt"), _) => {
                return Err(refuse(
                    "a Prisma BigInt value (JavaScript's bigint is not supported: returning one answers 500 as `JSON.stringify` does)",
                ));
            }
            (Some(tag), _) => {
                return Err(refuse(format!("a Prisma {tag} value")));
            }
            (None, _) => {
                let mut out = Object::new();
                for (key, item) in object {
                    out.set(JsString::from(key.as_str()), deserialize(item)?);
                }
                Value::from_object(out)
            }
        },
    })
}
