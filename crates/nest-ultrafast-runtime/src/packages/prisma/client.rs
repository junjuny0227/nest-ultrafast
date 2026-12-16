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

use super::adapter::PgQueryable;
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
];

/// node-pg's default pool size.
const MAX: usize = 10;

struct Client {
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

fn refuse(what: impl Into<String>) -> Thrown {
    Thrown::unsupported(what.into())
}

fn client_of(key: &str) -> Result<Arc<Client>, Thrown> {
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

fn string_arg(args: &[Value], index: usize) -> String {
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
    let client = client_of(&string_arg(&args, 0))?;
    let model = string_arg(&args, 1);
    let action = string_arg(&args, 2);
    let user_args = args.get(3).cloned().unwrap_or(Value::Undefined);
    let Some(&(_, protocol)) = ACTIONS.iter().find(|(name, _)| *name == action) else {
        return Err(refuse(format!("the Prisma action `{action}`")));
    };
    if !client.models.contains_key(&model) {
        return Err(refuse(format!("the Prisma model `{model}`")));
    }
    let request = json!({
        "modelName": model,
        "action": protocol,
        "query": serialize_query(&client, &model, &action, &user_args)?,
    });
    let parameterized = parameterize_query(&request, &client.graph).map_err(refuse)?;
    let key = super::js_json(&parameterized.query);
    let plan = {
        let cached = client
            .plans
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&key)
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
                client
                    .plans
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .insert(key, Arc::clone(&plan));
                plan
            }
        }
    };
    let pool = Arc::clone(
        client
            .pool
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get_or_insert_with(|| Pool::with_max(client.config.clone(), client.max)),
    );
    let scope = parameterized.values.into_iter().collect();
    let count = action == "count";
    let promise = Promise::pending();
    let settle = Arc::clone(&promise);
    io::spawn(
        async move {
            let queryable = PgQueryable { pool };
            plan::run(&plan, scope, &queryable).await
        },
        move |result: Result<J, Failure>| {
            settle.settle(result.map_err(failure).and_then(|data| {
                let data = if count {
                    data["_count"]["_all"].clone()
                } else {
                    data
                };
                deserialize(&data)
            }));
        },
    );
    Ok(Value::Promise(promise))
}

/// The error the client throws for a failed plan.
fn failure(failure: Failure) -> Thrown {
    match failure {
        // `PrismaClientKnownRequestError` (P2025 of `*OrThrow`): its message names the
        // call site, which is not reproduced, so only its fate is (an unhandled one
        // answers 500).
        Failure::Known { code, .. } => Thrown::error(format!(
            "PrismaClientKnownRequestError {code}: the message of a Prisma error is not reproduced"
        ))
        .unprintable("the message of a Prisma error names the call site"),
        Failure::Database(error) => refuse(format!(
            "the database error `{error}` under Prisma (adapter-pg's error mapping is not reproduced)"
        )),
        Failure::Unsupported(what) => refuse(what),
        Failure::Other(message) => refuse(format!("the Prisma interpreter error `{message}`")),
    }
}

/// `serializeJsonQuery()`'s `query` (`{ arguments, selection }`) for the reads.
fn serialize_query(client: &Client, model: &str, action: &str, args: &Value) -> Result<J, Thrown> {
    let entries: Vec<(String, Value)> = match args {
        Value::Undefined => Vec::new(),
        Value::Object(object) if object.borrow().is_plain() => object
            .borrow()
            .entries()
            .map(|(key, value)| (key.to_string_lossy(), value.clone()))
            .collect(),
        _ => return Err(refuse("Prisma query arguments that are no plain object")),
    };
    let get = |name: &str| entries.iter().find(|(k, _)| k == name).map(|(_, v)| v);
    if get("$type").is_some_and(Value::truthy) {
        return Err(refuse("Prisma query arguments with a `$type` key"));
    }
    for name in ["include", "omit"] {
        if get(name).is_some_and(|v| !matches!(v, Value::Undefined)) {
            return Err(refuse(format!(
                "`{name}` in Prisma query arguments (relations and omissions are not supported yet)"
            )));
        }
    }
    let rest = || {
        entries
            .iter()
            .filter(|(k, _)| !matches!(k.as_str(), "select" | "include" | "omit"))
    };
    let mut arguments = Map::new();
    if action == "count" {
        // `count()`'s `desugarUserArgs`: `select: { _count: { select: { _all: true } } }`.
        if matches!(get("select"), Some(Value::Object(_) | Value::Array(_))) {
            return Err(refuse(
                "`count({ select })` (counting fields) is not supported yet",
            ));
        }
        for (key, value) in rest() {
            if matches!(key.as_str(), "_avg" | "_count" | "_sum" | "_min" | "_max") {
                return Err(refuse(format!("`{key}` in `count()` arguments")));
            }
            put_argument(&mut arguments, key, value)?;
        }
        return Ok(json!({
            "arguments": arguments,
            "selection": { "_count": { "arguments": {}, "selection": { "_all": true } } },
        }));
    }
    for (key, value) in rest() {
        put_argument(&mut arguments, key, value)?;
    }
    let selection = match get("select") {
        Some(select) if select.truthy() => explicit_selection(client, model, select)?,
        _ => json!({ "$composites": true, "$scalars": true }),
    };
    Ok(json!({ "arguments": arguments, "selection": selection }))
}

/// `createExplicitSelection()` for scalar fields.
fn explicit_selection(client: &Client, model: &str, select: &Value) -> Result<J, Thrown> {
    let Value::Object(object) = select else {
        return Err(refuse("a Prisma `select` that is no object"));
    };
    if !object.borrow().is_plain() {
        return Err(refuse("a Prisma `select` that is no plain object"));
    }
    let fields = client.models[model]["fields"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let mut selection = Map::new();
    let entries: Vec<(String, Value)> = object
        .borrow()
        .entries()
        .map(|(key, value)| (key.to_string_lossy(), value.clone()))
        .collect();
    for (key, value) in entries {
        let field = fields
            .iter()
            .find(|f| f["name"].as_str() == Some(key.as_str()));
        match value {
            Value::Bool(false) | Value::Undefined => {
                selection.insert(key, J::Bool(false));
            }
            Value::Bool(true) if field.is_some_and(|f| f["kind"] != "object") => {
                selection.insert(key, J::Bool(true));
            }
            _ => {
                return Err(refuse(format!(
                    "`select: {{ {key}: ... }}` (only scalar fields with `true` or `false` are supported yet)"
                )));
            }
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
                    item => argument(item),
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
                put_argument(&mut out, key, value)?;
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
            (Some(tag), _) => {
                return Err(refuse(format!(
                    "a Prisma {tag} value (BigInt, Decimal and Bytes are not supported yet)"
                )));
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
