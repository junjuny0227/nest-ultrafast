//! `client-engine-runtime/src/interpreter` (Prisma 7.10.1): the query interpreter that
//! runs a compiled plan (`query-interpreter.ts`), renders its SQL templates
//! (`render-query.ts`), shapes rows (`serialize-sql.ts`), checks data rules
//! (`validation.ts`) and maps results to the JSON protocol's tagged values
//! (`data-mapper.ts`). The plan is the JSON of [`query_compiler::Expression`].
//!
//! Every node of the plan is interpreted (`join`, `concat` and `sum` run their children
//! at once, as `Promise.all` does; `transaction` opens the internal transaction the
//! client's `TransactionManager` would, on one pooled connection); a shape outside the
//! reproduced set (non-empty `nested` in-memory operations, a `lastInsertId` field
//! initializer, chunked statements) answers [`Failure::Unsupported`] before any SQL of
//! the plan runs, so a plan either runs exactly as Prisma's or not at all.

use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll};

use serde_json::{Map, Value as J, json};

use super::generators::Generators;

/// Why a plan did not produce a result.
#[derive(Debug)]
pub enum Failure {
    /// `UserFacingError(message, code, meta)`: the client throws a
    /// `PrismaClientKnownRequestError` with this code and meta.
    Known {
        code: String,
        message: String,
        meta: J,
    },
    /// A database error, as adapter-pg's `DriverAdapterError` carries it.
    Database(crate::pg::QueryError),
    /// A form of the plan the runtime does not reproduce.
    Unsupported(String),
    /// A plain `Error` the interpreter throws (`Required value is empty`, ...).
    Other(String),
}

/// One rendered statement (`SqlQuery`): text, arguments and their types.
#[derive(Clone, Debug)]
pub struct SqlQuery {
    pub sql: String,
    pub args: Vec<J>,
    pub arg_types: Vec<J>,
}

/// `SqlResultSet`: column names, their Postgres type oids and rows of adapter-pg values.
#[derive(Debug, Default)]
pub struct ResultSet {
    pub columns: Vec<String>,
    pub oids: Vec<u32>,
    pub rows: Vec<Vec<J>>,
}

pub type Pending<'a, T> = Pin<Box<dyn Future<Output = Result<T, Failure>> + Send + 'a>>;

/// What runs the statements: adapter-pg on the pool (`SqlQueryable`), or on the one
/// connection of a transaction.
pub trait Queryable: Sync + Send {
    fn query_raw(&self, query: SqlQuery) -> Pending<'_, ResultSet>;
    fn execute_raw(&self, query: SqlQuery) -> Pending<'_, f64>;
    /// `startTransaction()` (a pooled connection that ran `BEGIN`), or `None` when this
    /// queryable already is a transaction (the interpreter then runs on it directly).
    fn begin(&self) -> Pending<'_, Option<Box<dyn Queryable>>>;
    /// `commit()` / `rollback()` of a transaction: its connection goes back to the pool
    /// (the `COMMIT` or `ROLLBACK` statement was sent before).
    fn release(&self);
}

/// Bind values beyond which Prisma splits a statement (`#providerMaxChunkSize` for
/// postgres: adapter-pg reports no `maxBindValues`).
const MAX_CHUNK: usize = 32766;

/// The marker the interpreter uses for a JavaScript `Date` (a DateTime placeholder is
/// evaluated to `new Date(value)`): its time value.
pub const DATE: &str = "prisma__date";

/// The marker for a `Buffer` adapter-pg returns for a `bytea` column: its bytes.
pub const BYTES: &str = "prisma__bytes";

type Scope = HashMap<String, J>;

/// `QueryInterpreter.run(plan, { scope: placeholderValues })`.
pub async fn run(plan: &J, scope: Scope, queryable: &dyn Queryable) -> Result<J, Failure> {
    check(plan)?;
    let generators = Generators::default();
    // `run(...).catch(rethrowAsUserFacing)`: a database error outside a statement
    // (`BEGIN`, `COMMIT`) too.
    interpret(plan, &scope, queryable, &generators)
        .await
        .map_err(|error| user_facing(error, false))
}

/// Refuses a plan with a node outside the reproduced set before anything runs.
fn check(node: &J) -> Result<(), Failure> {
    let kind = node.get("type").and_then(J::as_str).unwrap_or_default();
    let args = node.get("args").unwrap_or(&J::Null);
    match kind {
        "value" | "get" | "getFirstNonEmpty" | "unit" | "query" | "execute" => Ok(()),
        "seq" | "sum" | "concat" => args.as_array().into_iter().flatten().try_for_each(check),
        "let" => {
            for binding in args["bindings"].as_array().into_iter().flatten() {
                check(&binding["expr"])?;
            }
            check(&args["expr"])
        }
        "unique" | "required" | "reverse" | "transaction" => check(args),
        "diff" => {
            check(&args["from"])?;
            check(&args["to"])
        }
        "initializeRecord" => {
            for initializer in args["fields"]
                .as_object()
                .into_iter()
                .flatten()
                .map(|f| f.1)
            {
                if initializer["type"] != "value" {
                    return Err(Failure::Unsupported(format!(
                        "the Prisma field initializer `{}` (an insert id the database does not return)",
                        initializer["type"].as_str().unwrap_or_default()
                    )));
                }
            }
            check(&args["expr"])
        }
        "mapRecord" => {
            for op in args["fields"]
                .as_object()
                .into_iter()
                .flatten()
                .map(|f| f.1)
            {
                if !matches!(
                    op["type"].as_str(),
                    Some("set" | "add" | "subtract" | "multiply" | "divide")
                ) {
                    return Err(Failure::Unsupported(
                        "a Prisma field operation of an unknown shape".into(),
                    ));
                }
            }
            check(&args["expr"])
        }
        "process" => {
            check_ops(&args["operations"])?;
            check(&args["expr"])
        }
        "join" => {
            check(&args["parent"])?;
            for child in args["children"].as_array().into_iter().flatten() {
                let on = child["on"].as_array();
                if !on.is_some_and(|on| {
                    on.iter().all(|pair| {
                        pair.as_array()
                            .is_some_and(|p| p.len() == 2 && p.iter().all(J::is_string))
                    })
                }) || !child["parentField"].is_string()
                    || !child["isRelationUnique"].is_boolean()
                {
                    return Err(Failure::Unsupported(
                        "a Prisma join of an unknown shape".into(),
                    ));
                }
                check(&child["child"])?;
            }
            Ok(())
        }
        "mapField" => check(&args["records"]),
        "dataMap" | "validate" => check(&args["expr"]),
        "if" => {
            check(&args["value"])?;
            check(&args["then"])?;
            check(&args["else"])
        }
        other => Err(Failure::Unsupported(format!(
            "a Prisma query whose plan needs `{other}`"
        ))),
    }
}

/// `InMemoryOps` of the shape the interpreter reproduces: `{ pagination: { cursor,
/// skip, take } | null, distinct: [field] | null, reverse, linkingFields: [field] |
/// null, nested: {} }`.
fn check_ops(ops: &J) -> Result<(), Failure> {
    let unknown =
        || Failure::Unsupported("Prisma in-memory record processing of an unknown shape".into());
    let ops = ops.as_object().ok_or_else(unknown)?;
    let names = |value: &J| {
        value.is_null()
            || value
                .as_array()
                .is_some_and(|names| names.iter().all(J::is_string))
    };
    for (key, value) in ops {
        let known = match key.as_str() {
            "reverse" => value.is_boolean(),
            "distinct" | "linkingFields" => names(value),
            "pagination" => {
                value.is_null()
                    || value.as_object().is_some_and(|p| {
                        p.iter().all(|(k, v)| match k.as_str() {
                            "cursor" => v.is_null() || v.is_object(),
                            "skip" | "take" => v.is_null() || v.is_number(),
                            _ => false,
                        })
                    })
            }
            // Operations on the records of a relation inside each record: the plans of
            // the query strategy (no `relationJoins`) never have them, and Node applies
            // them to child records parents share, which the interpreter copies.
            "nested" => value.as_object().is_some_and(Map::is_empty),
            _ => false,
        };
        if !known {
            return Err(unknown());
        }
    }
    Ok(())
}

fn interpret<'a>(
    node: &'a J,
    scope: &'a Scope,
    queryable: &'a dyn Queryable,
    gens: &'a Generators,
) -> Pending<'a, J> {
    Box::pin(async move {
        let kind = node.get("type").and_then(J::as_str).unwrap_or_default();
        let args = node.get("args").unwrap_or(&J::Null);
        match kind {
            "value" => evaluate(args, scope, gens),
            "seq" => {
                let mut result = J::Null;
                for arg in args.as_array().into_iter().flatten() {
                    result = interpret(arg, scope, queryable, gens).await?;
                }
                Ok(result)
            }
            "get" => Ok(scope
                .get(args["name"].as_str().unwrap_or_default())
                .cloned()
                .unwrap_or(J::Null)),
            "let" => {
                let mut nested = scope.clone();
                for binding in args["bindings"].as_array().into_iter().flatten() {
                    let value = interpret(&binding["expr"], &nested, queryable, gens).await?;
                    nested.insert(
                        binding["name"].as_str().unwrap_or_default().to_owned(),
                        value,
                    );
                }
                interpret(&args["expr"], &nested, queryable, gens).await
            }
            "getFirstNonEmpty" => {
                for name in args["names"].as_array().into_iter().flatten() {
                    let value = scope
                        .get(name.as_str().unwrap_or_default())
                        .cloned()
                        .unwrap_or(J::Null);
                    if !is_empty(&value) {
                        return Ok(value);
                    }
                }
                Ok(J::Array(Vec::new()))
            }
            // `Promise.all(node.args.map(...))`.
            "concat" => {
                let mut parts = Vec::new();
                for part in children(args, scope, queryable, gens).await? {
                    match part {
                        J::Array(items) => parts.extend(items),
                        other => parts.push(other),
                    }
                }
                Ok(J::Array(parts))
            }
            "sum" => {
                let mut total: Option<f64> = None;
                for part in children(args, scope, queryable, gens).await? {
                    let part = as_number(&part)?;
                    total = Some(total.map_or(part, |sum| sum + part));
                }
                Ok(number(total.unwrap_or(0.0)))
            }
            "execute" => {
                let query = render(args, scope, gens)?;
                let raw = args["type"] == "rawSql";
                let count = queryable
                    .execute_raw(query)
                    .await
                    .map_err(|e| user_facing(e, raw))?;
                Ok(number(count))
            }
            "query" => {
                let query = render(args, scope, gens)?;
                let raw = args["type"] == "rawSql";
                let result = queryable
                    .query_raw(query)
                    .await
                    .map_err(|e| user_facing(e, raw))?;
                if raw {
                    serialize_raw_sql(result)
                } else {
                    Ok(serialize_sql(result))
                }
            }
            "transaction" => {
                let Some(transaction) = queryable.begin().await? else {
                    return interpret(args, scope, queryable, gens).await;
                };
                let result = interpret(args, scope, &*transaction, gens).await;
                let simple = |sql: &str| SqlQuery {
                    sql: sql.into(),
                    args: Vec::new(),
                    arg_types: Vec::new(),
                };
                match result {
                    Ok(value) => {
                        // `executeRaw(COMMIT)`, then `commit()`; a failed COMMIT is followed
                        // by `rollback()` (no statement) and rejects.
                        let committed = transaction.execute_raw(simple("COMMIT")).await;
                        transaction.release();
                        committed?;
                        Ok(value)
                    }
                    Err(error) => {
                        // `executeRaw(ROLLBACK)` (its failure only logged), then `rollback()`;
                        // the error that caused it is rethrown.
                        let _ = transaction.execute_raw(simple("ROLLBACK")).await;
                        transaction.release();
                        Err(error)
                    }
                }
            }
            "diff" => {
                let from = interpret(&args["from"], scope, queryable, gens).await?;
                let to = interpret(&args["to"], scope, queryable, gens).await?;
                let fields: Vec<&str> = args["fields"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(J::as_str)
                    .collect();
                let key = |item: &J| -> Result<Option<String>, Failure> {
                    match item {
                        J::Null => Ok(None),
                        J::Object(_) => Ok(Some(super::records::key_of(item, &fields))),
                        other => Err(Failure::Other(format!(
                            "Expected object, got {}",
                            super::records::type_of(other)
                        ))),
                    }
                };
                let to_keys = as_list(to)
                    .iter()
                    .map(key)
                    .collect::<Result<std::collections::HashSet<_>, _>>()?;
                let mut kept = Vec::new();
                for item in as_list(from) {
                    if !to_keys.contains(&key(&item)?) {
                        kept.push(item);
                    }
                }
                Ok(J::Array(kept))
            }
            "initializeRecord" => {
                interpret(&args["expr"], scope, queryable, gens).await?;
                let mut record = Map::new();
                for (key, initializer) in args["fields"].as_object().into_iter().flatten() {
                    record.insert(key.clone(), evaluate(&initializer["value"], scope, gens)?);
                }
                Ok(J::Object(record))
            }
            "mapRecord" => {
                let value = interpret(&args["expr"], scope, queryable, gens).await?;
                let mut record = match value {
                    J::Null => Map::new(),
                    J::Object(record) => record,
                    other => {
                        return Err(Failure::Other(format!(
                            "Expected object, got {}",
                            super::records::type_of(&other)
                        )));
                    }
                };
                for (key, op) in args["fields"].as_object().into_iter().flatten() {
                    let operand = evaluate(&op["value"], scope, gens)?;
                    let current = || match record.get(key) {
                        Some(value) => as_number(value),
                        None => Err(Failure::Other("Expected number, got undefined".into())),
                    };
                    let value = match op["type"].as_str().unwrap_or_default() {
                        "set" => operand,
                        "add" => number(current()? + as_number(&operand)?),
                        "subtract" => number(current()? - as_number(&operand)?),
                        "multiply" => number(current()? * as_number(&operand)?),
                        _ => {
                            let (lhs, rhs) = (current()?, as_number(&operand)?);
                            if rhs == 0.0 {
                                J::Null
                            } else {
                                number(lhs / rhs)
                            }
                        }
                    };
                    record.insert(key.clone(), value);
                }
                Ok(J::Object(record))
            }
            "process" => {
                let value = interpret(&args["expr"], scope, queryable, gens).await?;
                let mut ops = args["operations"].clone();
                evaluate_processing_parameters(&mut ops, scope, gens)?;
                super::records::process(value, &ops)
            }
            "join" => {
                let parent = interpret(&args["parent"], scope, queryable, gens).await?;
                if parent.is_null() {
                    return Ok(J::Null);
                }
                let joins: Vec<&J> = args["children"].as_array().into_iter().flatten().collect();
                // `Promise.all(children.map(...))`: every child starts before any is awaited.
                let children = all(joins
                    .iter()
                    .map(|join| interpret(&join["child"], scope, queryable, gens))
                    .collect())
                .await
                .into_iter()
                .collect::<Result<Vec<_>, _>>()?;
                super::records::attach(
                    parent,
                    &joins,
                    children,
                    args["canAssumeStrictEquality"].as_bool() == Some(true),
                )
            }
            "reverse" => Ok(match interpret(args, scope, queryable, gens).await? {
                J::Array(mut items) => {
                    items.reverse();
                    J::Array(items)
                }
                other => other,
            }),
            "unique" => match interpret(args, scope, queryable, gens).await? {
                J::Array(items) if items.len() > 1 => Err(Failure::Other(format!(
                    "Expected zero or one element, got {}",
                    items.len()
                ))),
                J::Array(items) => Ok(items.into_iter().next().unwrap_or(J::Null)),
                other => Ok(other),
            },
            "required" => {
                let value = interpret(args, scope, queryable, gens).await?;
                if is_empty(&value) {
                    return Err(Failure::Other("Required value is empty".into()));
                }
                Ok(value)
            }
            "mapField" => {
                let value = interpret(&args["records"], scope, queryable, gens).await?;
                Ok(map_field(value, args["field"].as_str().unwrap_or_default()))
            }
            "dataMap" => {
                let value = interpret(&args["expr"], scope, queryable, gens).await?;
                apply_data_map(&value, &args["structure"], &args["enums"])
            }
            "validate" => {
                let value = interpret(&args["expr"], scope, queryable, gens).await?;
                validate(&value, args)?;
                Ok(value)
            }
            "if" => {
                let value = interpret(&args["value"], scope, queryable, gens).await?;
                if satisfies(&value, &args["rule"])? {
                    interpret(&args["then"], scope, queryable, gens).await
                } else {
                    interpret(&args["else"], scope, queryable, gens).await
                }
            }
            "unit" => Ok(J::Null),
            other => Err(Failure::Unsupported(format!(
                "the Prisma plan node `{other}`"
            ))),
        }
    })
}

fn number(x: f64) -> J {
    super::js_number(x)
}

/// The values of a node's children, run at once (`Promise.all`).
async fn children<'a>(
    args: &'a J,
    scope: &'a Scope,
    queryable: &'a dyn Queryable,
    gens: &'a Generators,
) -> Result<Vec<J>, Failure> {
    all(args
        .as_array()
        .into_iter()
        .flatten()
        .map(|arg| interpret(arg, scope, queryable, gens))
        .collect())
    .await
    .into_iter()
    .collect()
}

/// `asList(value)`.
fn as_list(value: J) -> Vec<J> {
    match value {
        J::Array(items) => items,
        other => vec![other],
    }
}

/// `Promise.all` of plan futures: each is first polled in order, so their statements
/// take pooled connections in the order Node's would, then all run at once.
struct All<'a> {
    pending: Vec<Option<Pending<'a, J>>>,
    done: Vec<Option<Result<J, Failure>>>,
}

fn all(futures: Vec<Pending<'_, J>>) -> All<'_> {
    All {
        done: futures.iter().map(|_| None).collect(),
        pending: futures.into_iter().map(Some).collect(),
    }
}

impl Future for All<'_> {
    type Output = Vec<Result<J, Failure>>;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let this = self.get_mut();
        for (slot, done) in this.pending.iter_mut().zip(this.done.iter_mut()) {
            if let Some(future) = slot
                && let Poll::Ready(result) = future.as_mut().poll(cx)
            {
                *done = Some(result);
                *slot = None;
            }
        }
        if this.pending.iter().any(Option::is_some) {
            return Poll::Pending;
        }
        Poll::Ready(this.done.iter_mut().filter_map(Option::take).collect())
    }
}

/// `evaluateProcessingParameters(ops, scope)`: the cursor's placeholders (`nested`
/// is empty: [`check_ops`]).
fn evaluate_processing_parameters(
    ops: &mut J,
    scope: &Scope,
    gens: &Generators,
) -> Result<(), Failure> {
    if let Some(cursor) = ops
        .get_mut("pagination")
        .and_then(|p| p.get_mut("cursor"))
        .and_then(J::as_object_mut)
    {
        for value in cursor.values_mut() {
            *value = evaluate(value, scope, gens)?;
        }
    }
    Ok(())
}

fn is_empty(value: &J) -> bool {
    match value {
        J::Array(items) => items.is_empty(),
        J::Null => true,
        _ => false,
    }
}

/// `asNumber`.
fn as_number(value: &J) -> Result<f64, Failure> {
    match value {
        J::Number(n) => Ok(n.as_f64().unwrap_or(f64::NAN)),
        J::String(text) => Ok(crate::js::number::from_js_string(
            &crate::js::JsString::from(text.as_str()),
        )),
        _ => Err(Failure::Other("Expected number".into())),
    }
}

/// `mapField(value, field)`.
fn map_field(value: J, field: &str) -> J {
    match value {
        J::Array(items) => J::Array(
            items
                .into_iter()
                .map(|item| map_field(item, field))
                .collect(),
        ),
        J::Object(mut object) => match object.remove(field) {
            Some(J::Null) | None => J::Null,
            Some(found) => found,
        },
        other => other,
    }
}

fn is_placeholder(value: &J) -> bool {
    value.get("prisma__type").and_then(J::as_str) == Some("param")
}

/// `evaluateArg(arg, scope, generators)`.
fn evaluate(arg: &J, scope: &Scope, gens: &Generators) -> Result<J, Failure> {
    let mut arg = arg.clone();
    loop {
        if is_placeholder(&arg) {
            let name = arg["prisma__value"]["name"]
                .as_str()
                .unwrap_or_default()
                .to_owned();
            let found = scope.get(&name).cloned().ok_or_else(|| {
                Failure::Other(format!("Missing value for query variable {name}"))
            })?;
            arg = match (&found, arg["prisma__value"]["type"].as_str()) {
                (J::String(text), Some("DateTime")) => date(text)?,
                _ => found,
            };
        } else if arg.get("prisma__type").and_then(J::as_str) == Some("generatorCall") {
            let name = arg["prisma__value"]["name"].as_str().unwrap_or_default();
            let values = arg["prisma__value"]["args"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|value| evaluate(value, scope, gens))
                .collect::<Result<Vec<_>, _>>()?;
            arg = gens.generate(name, &values)?;
        } else {
            break;
        }
    }
    if let J::Array(items) = arg {
        return items
            .iter()
            .map(|item| evaluate(item, scope, gens))
            .collect::<Result<_, _>>()
            .map(J::Array);
    }
    Ok(arg)
}

/// `new Date(text)` as the interpreter's Date marker.
pub fn date(text: &str) -> Result<J, Failure> {
    let time = crate::js::date::parse_value(text)
        .map_err(|_| Failure::Unsupported(format!("the Prisma DateTime value {text:?}")))?;
    Ok(json!({ DATE: super::js_number(time) }))
}

/// `renderQuery(dbQuery, scope, generators, maxChunkSize)` for `templateSql` (a
/// statement that Prisma would split into chunks is refused).
fn render(query: &J, scope: &Scope, gens: &Generators) -> Result<SqlQuery, Failure> {
    let params = query["args"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|arg| evaluate(arg, scope, gens))
        .collect::<Result<Vec<_>, _>>()?;
    if query["type"].as_str() == Some("rawSql") {
        // `renderRawSql`: the text and the arguments as they are.
        return Ok(SqlQuery {
            sql: query["sql"].as_str().unwrap_or_default().to_owned(),
            args: params,
            arg_types: query["argTypes"].as_array().cloned().unwrap_or_default(),
        });
    }
    if query["type"].as_str() != Some("templateSql") {
        return Err(Failure::Unsupported(
            "a Prisma statement of an unknown kind".into(),
        ));
    }
    let arg_types = query["argTypes"].as_array().cloned().unwrap_or_default();
    let format = &query["placeholderFormat"];
    let prefix = format["prefix"].as_str().unwrap_or("$");
    let numbered = format["hasNumbering"].as_bool().unwrap_or(true);
    let placeholder = |n: &mut usize| {
        let text = if numbered {
            format!("{prefix}{n}")
        } else {
            prefix.to_owned()
        };
        *n += 1;
        text
    };
    let mut sql = String::new();
    let mut number = 1usize;
    let mut args = Vec::new();
    let mut types = Vec::new();
    let mut index = 0usize;
    let malformed = || Failure::Other("Malformed query template.".into());
    for fragment in query["fragments"].as_array().into_iter().flatten() {
        match fragment["type"].as_str().unwrap_or_default() {
            "stringChunk" => sql.push_str(fragment["chunk"].as_str().unwrap_or_default()),
            "parameter" => {
                let value = params.get(index).cloned().ok_or_else(malformed)?;
                let kind = arg_types.get(index).cloned().unwrap_or(J::Null);
                index += 1;
                sql.push_str(&placeholder(&mut number));
                args.push(value);
                types.push(kind);
            }
            "parameterTuple" => {
                let value = params.get(index).cloned().ok_or_else(malformed)?;
                let kind = arg_types.get(index).cloned().unwrap_or(J::Null);
                index += 1;
                let items = match value {
                    J::Array(items) => items,
                    other => vec![other],
                };
                let prefix_item = fragment["itemPrefix"].as_str().unwrap_or_default();
                let suffix_item = fragment["itemSuffix"].as_str().unwrap_or_default();
                let separator = fragment["itemSeparator"].as_str().unwrap_or(",");
                let rendered = if items.is_empty() {
                    "NULL".to_owned()
                } else {
                    items
                        .iter()
                        .map(|_| format!("{prefix_item}{}{suffix_item}", placeholder(&mut number)))
                        .collect::<Vec<_>>()
                        .join(separator)
                };
                sql.push('(');
                sql.push_str(&rendered);
                sql.push(')');
                let elements = if kind["arity"].as_str() == Some("tuple") {
                    kind["elements"].as_array().cloned().unwrap_or_default()
                } else {
                    vec![kind]
                };
                if elements.is_empty() || items.len() % elements.len() != 0 {
                    return Err(malformed());
                }
                for _ in 0..items.len() / elements.len() {
                    types.extend(elements.iter().cloned());
                }
                args.extend(items);
            }
            "parameterTupleList" => {
                // `createMany`'s rows: `(itemPrefix $1 itemSeparator $2 ... itemSuffix)`
                // joined by the group separator, every element typed by the argument type.
                let value = params.get(index).cloned().ok_or_else(malformed)?;
                let kind = arg_types.get(index).cloned().unwrap_or(J::Null);
                index += 1;
                let J::Array(tuples) = value else {
                    return Err(Failure::Other(
                        "Malformed query template. Tuple list expected.".into(),
                    ));
                };
                if tuples.is_empty() {
                    return Err(Failure::Other(
                        "Malformed query template. Tuple list cannot be empty.".into(),
                    ));
                }
                let text = |key: &str| fragment[key].as_str().unwrap_or_default();
                let mut groups = Vec::new();
                let mut flat = Vec::new();
                for tuple in tuples {
                    let J::Array(items) = tuple else {
                        return Err(Failure::Other(
                            "Malformed query template. Tuple expected.".into(),
                        ));
                    };
                    let elements: Vec<String> =
                        items.iter().map(|_| placeholder(&mut number)).collect();
                    groups.push(format!(
                        "{}{}{}",
                        text("itemPrefix"),
                        elements.join(text("itemSeparator")),
                        text("itemSuffix")
                    ));
                    flat.extend(items);
                }
                sql.push_str(&groups.join(text("groupSeparator")));
                let elements = if kind["arity"].as_str() == Some("tuple") {
                    kind["elements"].as_array().cloned().unwrap_or_default()
                } else {
                    vec![kind]
                };
                if elements.is_empty() || flat.len() % elements.len() != 0 {
                    return Err(malformed());
                }
                for _ in 0..flat.len() / elements.len() {
                    types.extend(elements.iter().cloned());
                }
                args.extend(flat);
            }
            _ => return Err(malformed()),
        }
    }
    if query["chunkable"].as_bool() == Some(true) && args.len() > MAX_CHUNK {
        return Err(Failure::Unsupported(format!(
            "a Prisma statement with more than {MAX_CHUNK} parameters (Prisma splits it into chunks)"
        )));
    }
    Ok(SqlQuery {
        sql,
        args,
        arg_types: types,
    })
}

/// `serializeSql(resultSet)`: one object per row, keyed by column name (a repeated
/// name keeps its first position and its last value).
fn serialize_sql(result: ResultSet) -> J {
    J::Array(
        result
            .rows
            .into_iter()
            .map(|row| {
                let mut object = Map::new();
                for (name, value) in result.columns.iter().zip(row) {
                    object.insert(name.clone(), value);
                }
                J::Object(object)
            })
            .collect(),
    )
}

/// `serializeRawSql(resultSet)`: `{ columns, types, rows }` with each column's type
/// from adapter-pg's `fieldToColumnType(oid)` and the values `serializeRawValue` makes.
fn serialize_raw_sql(result: ResultSet) -> Result<J, Failure> {
    let types = result
        .oids
        .iter()
        .map(|&oid| raw_column_type(oid))
        .collect::<Result<Vec<_>, _>>()?;
    let mut rows = Vec::with_capacity(result.rows.len());
    for row in result.rows {
        let mut values = Vec::with_capacity(row.len());
        for (value, kind) in row.into_iter().zip(&types) {
            values.push(serialize_raw_value(value, kind)?);
        }
        rows.push(J::Array(values));
    }
    Ok(json!({ "columns": result.columns, "types": types, "rows": rows }))
}

/// `serializeColumnType(fieldToColumnType(oid))` for the scalar types (arrays are
/// refused by the adapter's parsers before this).
fn raw_column_type(oid: u32) -> Result<&'static str, Failure> {
    Ok(match oid {
        21 | 23 => "int",
        20 | 26 => "bigint",
        700 => "float",
        701 => "double",
        16 => "bool",
        1082 => "date",
        1083 | 1266 => "time",
        1114 | 1184 => "datetime",
        1700 | 790 => "decimal",
        114 | 3802 => "json",
        2950 => "uuid",
        1042 | 25 | 1043 | 1560 | 1562 | 869 | 650 | 142 | 19 => "string",
        17 => "bytes",
        oid if oid >= 16384 => "string",
        oid => {
            return Err(Failure::Unsupported(format!(
                "a raw SQL column of the Postgres type oid {oid} (adapter-pg answers UnsupportedNativeDataType)"
            )));
        }
    })
}

/// `serializeRawValue(value, type)`.
fn serialize_raw_value(value: J, kind: &str) -> Result<J, Failure> {
    if value.is_null() {
        return Ok(J::Null);
    }
    match kind {
        "int" => match &value {
            J::Number(_) | J::String(_) => Ok(number(as_number(&value)?.trunc())),
            _ => Err(Failure::Other("Cannot serialize value as Int32".into())),
        },
        // `BigInt(Math.trunc(n))` of a number; a string (pg-types' int8) stays.
        "bigint" => match &value {
            J::String(_) => Ok(value),
            _ => Err(Failure::Unsupported(
                "a raw SQL bigint column read as a number".into(),
            )),
        },
        // `JSON.parse(value)`, done by the client's side ([`RAW_JSON`]) so the object
        // is JavaScript's (its integer-like keys first).
        "json" => match &value {
            J::String(text) => Ok(json!({ RAW_JSON: text })),
            _ => Err(Failure::Other("Cannot serialize value as Json".into())),
        },
        "bool" => Ok(match &value {
            J::Bool(_) => value,
            J::String(text) => J::Bool(text == "true" || text == "1"),
            J::Number(n) => J::Bool(n.as_f64() == Some(1.0)),
            _ => return Err(Failure::Other("Cannot serialize value as Boolean".into())),
        }),
        _ => Ok(value),
    }
}

/// The marker of a `json` column's text in a raw result, which the client parses.
pub const RAW_JSON: &str = "prisma__rawJson";

/// The marker of a JavaScript `undefined` in a value the client builds (a key that is
/// there with no value: `{ table: error.table }` of a driver error without a table).
pub const UNDEFINED: &str = "prisma__undefined";

/// The marker of a `DriverAdapterError` in an error's `meta`: its `cause`.
pub const ADAPTER_ERROR: &str = "prisma__adapterError";

/// `rethrowAsUserFacing(error)` / `rethrowAsUserFacingRawError(error)` (`raw`) of a
/// database error: a known request error whose `meta.driverAdapterError` is the
/// `DriverAdapterError` adapter-pg's `convertDriverError` made.
pub fn user_facing(error: Failure, raw: bool) -> Failure {
    let Failure::Database(crate::pg::QueryError::Db(db)) = &error else {
        return error;
    };
    let Some(cause) = driver_error(db) else {
        return Failure::Unsupported(format!(
            "the database error `{}` under Prisma (adapter-pg maps it to a connection error that is not reproduced)",
            db.message()
        ));
    };
    let kind = cause["kind"].as_str().unwrap_or_default().to_owned();
    let field = |key: &str| cause.get(key).and_then(J::as_str).map(str::to_owned);
    let adapter = json!({ ADAPTER_ERROR: cause.clone() });
    let original = || {
        format!(
            "Code: `{}`. Message: `{}`",
            field("originalCode").unwrap_or_else(|| "N/A".into()),
            field("originalMessage").unwrap_or_else(|| "N/A".into())
        )
    };
    if raw {
        return Failure::Known {
            code: "P2010".into(),
            message: format!("Raw query failed. {}", original()),
            meta: json!({ "driverAdapterError": adapter }),
        };
    }
    let constraint = || match cause.get("constraint") {
        Some(c) if c.get("fields").is_some() => format!(
            "fields: ({})",
            c["fields"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|f| format!("`{}`", f.as_str().unwrap_or_default()))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        Some(c) if c.get("index").is_some() => {
            format!("constraint: `{}`", c["index"].as_str().unwrap_or_default())
        }
        _ => "(not available)".into(),
    };
    let or_na = |key: &str| field(key).unwrap_or_else(|| "(not available)".into());
    let (code, message) = match kind.as_str() {
        "LengthMismatch" => (
            "P2000",
            format!(
                "The provided value for the column is too long for the column's type. Column: {}",
                or_na("column")
            ),
        ),
        "UniqueConstraintViolation" => (
            "P2002",
            format!("Unique constraint failed on the {}", constraint()),
        ),
        "ForeignKeyConstraintViolation" | "RestrictViolation" => (
            "P2003",
            format!("Foreign key constraint violated on the {}", constraint()),
        ),
        "InvalidInputValue" => (
            "P2007",
            format!("Invalid input value: {}", or_na("message")),
        ),
        "NullConstraintViolation" => (
            "P2011",
            format!("Null constraint violation on the {}", constraint()),
        ),
        "ValueOutOfRange" => (
            "P2020",
            format!("Value out of range for the type: {}", or_na("cause")),
        ),
        "TableDoesNotExist" => (
            "P2021",
            format!(
                "The table `{}` does not exist in the current database.",
                or_na("table")
            ),
        ),
        "ColumnNotFound" => (
            "P2022",
            format!(
                "The column `{}` does not exist in the current database.",
                or_na("column")
            ),
        ),
        "TransactionWriteConflict" => (
            "P2034",
            "Transaction failed due to a write conflict or a deadlock. Please retry your transaction"
                .to_owned(),
        ),
        "TooManyConnections" => (
            "P2037",
            format!("Too many database connections opened: {}", or_na("cause")),
        ),
        _ => ("P2039", format!("Database error. {}", original())),
    };
    let mut meta = Map::new();
    meta.insert("driverAdapterError".into(), adapter);
    if kind == "UniqueConstraintViolation"
        && let Some(table) = field("table")
    {
        meta.insert("table".into(), J::String(table));
    }
    Failure::Known {
        code: code.into(),
        message,
        meta: J::Object(meta),
    }
}

/// adapter-pg's `convertDriverError` of a Postgres error: `{ originalCode,
/// originalMessage, ...mapDriverError(error) }`, or `None` for the codes it maps to
/// connection errors (a database that does not exist, authentication).
fn driver_error(db: &crate::pg::DbError) -> Option<J> {
    let text = |code: u8| db.field(code).map(|s| J::String(s.to_owned()));
    let undefined = || json!({ UNDEFINED: true });
    let or_undefined = |value: Option<J>| value.unwrap_or_else(undefined);
    let message = db.message().to_owned();
    let code = db.field(b'C').unwrap_or_default();
    // `error.detail?.match(/Key \(([^)]+)\)/)?.at(1)?.split(", ")`.
    let key_fields = || {
        let detail = db.field(b'D')?;
        let start = detail.find("Key (")? + 5;
        let rest = &detail[start..];
        let end = rest.find(')')?;
        (end > 0).then(|| {
            J::Array(
                rest[..end]
                    .split(", ")
                    .map(|f| J::String(f.to_owned()))
                    .collect(),
            )
        })
    };
    let mut cause = Map::new();
    cause.insert("originalCode".into(), J::String(code.to_owned()));
    cause.insert("originalMessage".into(), J::String(message.clone()));
    let mut put = |key: &str, value: J| {
        cause.insert(key.into(), value);
    };
    match code {
        "22001" => {
            put("kind", json!("LengthMismatch"));
            put("column", or_undefined(text(b'c')));
        }
        "22003" => {
            put("kind", json!("ValueOutOfRange"));
            put("cause", J::String(message));
        }
        "22P02" => {
            put("kind", json!("InvalidInputValue"));
            put("message", J::String(message));
        }
        "23505" => {
            let fields = key_fields();
            let constraint = match (text(b'n'), &fields) {
                (Some(index), _) => json!({ "index": index }),
                (None, Some(fields)) => json!({ "fields": fields }),
                (None, None) => undefined(),
            };
            let mut table = text(b't');
            if table.is_none()
                && let (Some(J::Array(fields)), Some(index)) = (&fields, db.field(b'n'))
                && !fields.is_empty()
            {
                let names: Vec<&str> = fields.iter().filter_map(J::as_str).collect();
                let suffix = format!("_{}_key", names.join("_"));
                if let Some(prefix) = index.strip_suffix(&suffix) {
                    table = Some(J::String(prefix.to_owned()));
                }
            }
            put("kind", json!("UniqueConstraintViolation"));
            put("constraint", constraint);
            put("table", or_undefined(table));
        }
        "23502" => {
            put("kind", json!("NullConstraintViolation"));
            put(
                "constraint",
                key_fields().map_or_else(undefined, |fields| json!({ "fields": fields })),
            );
        }
        "23503" | "23001" => {
            let constraint = match (text(b'c'), text(b'n')) {
                (Some(column), _) => json!({ "fields": [column] }),
                (None, Some(index)) => json!({ "index": index }),
                (None, None) => undefined(),
            };
            put(
                "kind",
                json!(if code == "23503" {
                    "ForeignKeyConstraintViolation"
                } else {
                    "RestrictViolation"
                }),
            );
            put("constraint", constraint);
        }
        "3D000" | "28000" | "28P01" | "42P04" => return None,
        "40001" | "40P01" => put("kind", json!("TransactionWriteConflict")),
        "42P01" => {
            // `error.message.split(" ").at(1)?.split('"').at(1)`.
            let table = message
                .split(' ')
                .nth(1)
                .and_then(|word| word.split('"').nth(1))
                .map(|t| J::String(t.to_owned()));
            put("kind", json!("TableDoesNotExist"));
            put("table", or_undefined(table));
        }
        "42703" => {
            // `message.match(/^column (.+) does not exist$/)?.at(1)` with `"x"` unquoted.
            let column = message
                .strip_prefix("column ")
                .and_then(|rest| rest.strip_suffix(" does not exist"))
                .filter(|raw| !raw.is_empty())
                .map(|raw| J::String(unquote_identifiers(raw)));
            put("kind", json!("ColumnNotFound"));
            put("column", or_undefined(column));
        }
        "53300" => {
            put("kind", json!("TooManyConnections"));
            put("cause", J::String(message));
        }
        _ => {
            put("kind", json!("postgres"));
            put("code", J::String(code.to_owned()));
            put("severity", or_undefined(text(b'S')).clone());
            put("message", J::String(message));
            put("detail", or_undefined(text(b'D')));
            put("column", or_undefined(text(b'c')));
            put("hint", or_undefined(text(b'H')));
        }
    }
    Some(J::Object(cause))
}

/// `raw.replace(/"((?:""|[^"])*)"/g, (_, id) => id.replaceAll('""', '"'))`.
fn unquote_identifiers(raw: &str) -> String {
    let chars: Vec<char> = raw.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '"' {
            let mut j = i + 1;
            let mut inner = String::new();
            let mut closed = false;
            while j < chars.len() {
                if chars[j] == '"' && chars.get(j + 1) == Some(&'"') {
                    inner.push('"');
                    j += 2;
                } else if chars[j] == '"' {
                    closed = true;
                    break;
                } else {
                    inner.push(chars[j]);
                    j += 1;
                }
            }
            if closed {
                out.push_str(&inner);
                i = j + 1;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

/// `doesSatisfyRule(data, rule)`.
fn satisfies(data: &J, rule: &J) -> Result<bool, Failure> {
    let expected = rule["args"].as_f64();
    let count = match data {
        J::Array(items) => items.len() as f64,
        J::Null => 0.0,
        _ => 1.0,
    };
    match rule["type"].as_str().unwrap_or_default() {
        "rowCountEq" => Ok(Some(count) == expected),
        "rowCountNeq" => Ok(Some(count) != expected),
        "affectedRowCountEq" => Ok(data.as_f64() == expected),
        "never" => Ok(false),
        other => Err(Failure::Unsupported(format!(
            "the Prisma data rule `{other}`"
        ))),
    }
}

/// `performValidation(data, rules, error)`.
fn validate(data: &J, args: &J) -> Result<(), Failure> {
    for rule in args["rules"].as_array().into_iter().flatten() {
        if !satisfies(data, rule)? {
            let context = args
                .get("context")
                .cloned()
                .unwrap_or(J::Object(Map::new()));
            let identifier = args["errorIdentifier"].as_str().unwrap_or_default();
            let text = |key: &str| context[key].as_str().unwrap_or_default().to_owned();
            let rows = match data {
                J::Array(items) => items.len().to_string(),
                other => super::js_json(other),
            };
            let (code, message) = match identifier {
                "RELATION_VIOLATION" => (
                    "P2014",
                    format!(
                        "The change you are trying to make would violate the required relation '{}' between the `{}` and `{}` models.",
                        text("relation"),
                        text("modelA"),
                        text("modelB")
                    ),
                ),
                "MISSING_RECORD" => (
                    "P2025",
                    format!(
                        "An operation failed because it depends on one or more records that were required but not found. No record was found for {}.",
                        text("operation")
                    ),
                ),
                "MISSING_RELATED_RECORD" => {
                    let needed = context["neededFor"]
                        .as_str()
                        .filter(|n| !n.is_empty())
                        .map(|n| format!(" (needed to {n})"))
                        .unwrap_or_default();
                    (
                        "P2025",
                        format!(
                            "An operation failed because it depends on one or more records that were required but not found. No '{}' record{needed} was found for {} on {} relation '{}'.",
                            text("model"),
                            text("operation"),
                            text("relationType"),
                            text("relation")
                        ),
                    )
                }
                "INCOMPLETE_CONNECT_INPUT" => (
                    "P2025",
                    format!(
                        "An operation failed because it depends on one or more records that were required but not found. Expected {} records to be connected, found only {rows}.",
                        super::js_json(&context["expectedRows"])
                    ),
                ),
                "INCOMPLETE_CONNECT_OUTPUT" => (
                    "P2018",
                    format!(
                        "The required connected records were not found. Expected {} records to be connected after connect operation on {} relation '{}', found {rows}.",
                        super::js_json(&context["expectedRows"]),
                        text("relationType"),
                        text("relation")
                    ),
                ),
                "RECORDS_NOT_CONNECTED" => (
                    "P2017",
                    format!(
                        "The records for relation `{}` between the `{}` and `{}` models are not connected.",
                        text("relation"),
                        text("parent"),
                        text("child")
                    ),
                ),
                other => {
                    return Err(Failure::Unsupported(format!(
                        "the Prisma validation error `{other}`"
                    )));
                }
            };
            return Err(Failure::Known {
                code: code.into(),
                message,
                meta: context,
            });
        }
    }
    Ok(())
}

fn mapper_error(message: String) -> Failure {
    Failure::Known {
        code: "P2023".into(),
        message,
        meta: J::Object(Map::new()),
    }
}

/// `applyDataMap(data, structure, enums)`.
fn apply_data_map(data: &J, structure: &J, enums: &J) -> Result<J, Failure> {
    match structure["type"].as_str().unwrap_or_default() {
        "affectedRows" => match data {
            J::Number(_) => Ok(json!({ "count": data })),
            _ => Err(mapper_error("Expected an affected rows count".into())),
        },
        "object" => map_array_or_object(
            data,
            &structure["fields"],
            enums,
            structure["skipNulls"].as_bool().unwrap_or(false),
        ),
        "field" => map_value(data, "<result>", &structure["fieldType"], enums),
        other => Err(Failure::Unsupported(format!(
            "the Prisma result node `{other}`"
        ))),
    }
}

fn map_array_or_object(data: &J, fields: &J, enums: &J, skip_nulls: bool) -> Result<J, Failure> {
    match data {
        J::Null => Ok(J::Null),
        J::Array(rows) => rows
            .iter()
            .filter(|row| !(skip_nulls && row.is_null()))
            .map(|row| map_object(row, fields, enums))
            .collect::<Result<_, _>>()
            .map(J::Array),
        J::Object(_) => map_object(data, fields, enums),
        J::String(text) => match serde_json::from_str::<J>(text) {
            Ok(decoded) => map_array_or_object(&decoded, fields, enums, skip_nulls),
            Err(_) => Err(mapper_error(
                "Expected an array or object, got a string that is not valid JSON".into(),
            )),
        },
        _ => Err(mapper_error("Expected an array or an object".into())),
    }
}

fn map_object(data: &J, fields: &J, enums: &J) -> Result<J, Failure> {
    let J::Object(row) = data else {
        return Err(mapper_error("Expected an object".into()));
    };
    let mut result = Map::new();
    for (name, node) in fields.as_object().into_iter().flatten() {
        match node["type"].as_str().unwrap_or_default() {
            "object" => {
                let target = match node["serializedName"].as_str() {
                    Some(serialized) => row.get(serialized).ok_or_else(|| {
                        mapper_error(format!("Missing data field (Object): '{name}'"))
                    })?,
                    None => data,
                };
                let mapped = map_array_or_object(
                    target,
                    &node["fields"],
                    enums,
                    node["skipNulls"].as_bool().unwrap_or(false),
                )?;
                result.insert(name.clone(), mapped);
            }
            "field" => {
                let db_name = node["dbName"].as_str().unwrap_or_default();
                let value = row.get(db_name).ok_or_else(|| {
                    mapper_error(format!("Missing data field (Value): '{db_name}'"))
                })?;
                result.insert(
                    name.clone(),
                    map_field_value(value, db_name, &node["fieldType"], enums)?,
                );
            }
            other => {
                return Err(mapper_error(format!(
                    "DataMapper: Invalid data mapping node type: '{other}'"
                )));
            }
        }
    }
    Ok(J::Object(result))
}

fn map_field_value(value: &J, column: &str, field_type: &J, enums: &J) -> Result<J, Failure> {
    let list = field_type["arity"].as_str() == Some("list");
    match value {
        J::Null => Ok(if list { J::Array(Vec::new()) } else { J::Null }),
        J::Array(items) if list => items
            .iter()
            .enumerate()
            .map(|(i, item)| map_value(item, &format!("{column}[{i}]"), field_type, enums))
            .collect::<Result<_, _>>()
            .map(J::Array),
        _ if list => Err(Failure::Unsupported(
            "a Prisma list column that is not an array".into(),
        )),
        _ => map_value(value, column, field_type, enums),
    }
}

fn tagged(tag: &str, value: J) -> J {
    json!({ "$type": tag, "value": value })
}

/// `mapValue(value, columnName, scalarType, enums)`.
fn map_value(value: &J, column: &str, scalar: &J, enums: &J) -> Result<J, Failure> {
    let bad = |what: &str| mapper_error(format!("Expected {what} in column '{column}'"));
    match scalar["type"].as_str().unwrap_or_default() {
        "unsupported" => Ok(value.clone()),
        "string" => match value {
            J::String(_) => Ok(value.clone()),
            _ => Err(bad("a string")),
        },
        "int" => match value {
            J::Number(n) => Ok(number(n.as_f64().unwrap_or(f64::NAN).trunc())),
            J::String(text) => {
                let x = as_number(value)?.trunc();
                if !x.is_finite() {
                    return Err(mapper_error(format!(
                        "Expected an integer in column '{column}', got string: {text}"
                    )));
                }
                if x.abs() > 9_007_199_254_740_991.0 {
                    return Err(mapper_error(format!(
                        "Integer value in column '{column}' is too large to represent as a JavaScript number without loss of precision, got: {text}. Consider using BigInt type."
                    )));
                }
                Ok(number(x))
            }
            _ => Err(bad("an integer")),
        },
        "bigint" => match value {
            J::Number(_) | J::String(_) => Ok(tagged("BigInt", value.clone())),
            _ => Err(bad("a bigint")),
        },
        "float" => match value {
            J::Number(_) => Ok(value.clone()),
            J::String(text) => {
                let x = as_number(value)?;
                if x.is_nan() && !matches!(text.to_lowercase().as_str(), "nan" | "+nan" | "-nan") {
                    return Err(bad("a float"));
                }
                Ok(number(x))
            }
            _ => Err(bad("a float")),
        },
        "boolean" => match value {
            J::Bool(_) => Ok(value.clone()),
            J::Number(n) => Ok(J::Bool(n.as_f64() == Some(1.0))),
            J::String(text) => match text.as_str() {
                "true" | "TRUE" | "1" => Ok(J::Bool(true)),
                "false" | "FALSE" | "0" => Ok(J::Bool(false)),
                _ => Err(bad("a boolean")),
            },
            _ => Err(bad("a boolean")),
        },
        "decimal" => match value {
            J::Number(_) | J::String(_) => Ok(tagged("Decimal", value.clone())),
            _ => Err(bad("a decimal")),
        },
        "datetime" => match value {
            J::String(text) => Ok(tagged("DateTime", J::String(normalize_date_time(text)))),
            J::Number(_) => Ok(tagged("DateTime", value.clone())),
            _ => Err(bad("a date")),
        },
        "object" => Ok(tagged("Json", J::String(super::js_json(value)))),
        "json" => match value {
            J::String(text) => Ok(tagged("Json", J::String(text.clone()))),
            _ => Err(Failure::Unsupported(
                "a Prisma Json column read as a non-string".into(),
            )),
        },
        "enum" => {
            let name = scalar["name"].as_str().unwrap_or_default();
            let Some(definition) = enums.get(name) else {
                return Err(mapper_error(format!("Unknown enum '{name}'")));
            };
            let key = match value {
                J::String(text) => text.clone(),
                other => super::js_json(other),
            };
            definition
                .get(&key)
                .cloned()
                .ok_or_else(|| mapper_error(format!("Value '{key}' not found in enum '{name}'")))
        }
        "bytes" => {
            use base64::Engine as _;
            let encode = |bytes: &[u8]| {
                Ok(tagged(
                    "Bytes",
                    J::String(base64::engine::general_purpose::STANDARD.encode(bytes)),
                ))
            };
            match (scalar["encoding"].as_str(), value) {
                (Some("base64"), J::String(_)) => Ok(tagged("Bytes", value.clone())),
                (Some("hex"), J::String(text)) if text.starts_with("\\x") => {
                    match super::records::hex(&text[2..]) {
                        Some(bytes) => encode(&bytes),
                        None => Err(Failure::Unsupported(
                            "a Prisma Bytes value in hex that Node's lenient decoder reads".into(),
                        )),
                    }
                }
                (Some("array"), _) => match super::records::bytes_of(value) {
                    Some(bytes) => encode(&bytes),
                    None => Err(Failure::Unsupported(format!(
                        "a Prisma Bytes value in column '{column}' that is no byte array"
                    ))),
                },
                _ => Err(Failure::Unsupported(format!(
                    "a Prisma Bytes value in column '{column}' of this encoding"
                ))),
            }
        }
        other => Err(Failure::Unsupported(format!(
            "the Prisma result type `{other}`"
        ))),
    }
}

/// `normalizeDateTime(dt)` with its `TIME_TZ_PATTERN`
/// (`/\d{2}:\d{2}:\d{2}(?:\.\d+)?(Z|[+-]\d{2}(:?\d{2})?)?$/`).
pub fn normalize_date_time(dt: &str) -> String {
    let Some((start, zone, minutes)) = time_zone_match(dt) else {
        return format!("{dt}T00:00:00Z");
    };
    let mut with_zone = dt.to_owned();
    match (zone, minutes) {
        (Some(z), false) if z != "Z" => with_zone.push_str(":00"),
        (None, _) => with_zone.push('Z'),
        _ => {}
    }
    if start == 0 {
        return format!("1970-01-01T{with_zone}");
    }
    let separator = start - 1;
    if with_zone.as_bytes().get(separator) == Some(&b' ') {
        with_zone.replace_range(separator..separator + 1, "T");
    }
    with_zone
}

/// The leftmost match of `TIME_TZ_PATTERN` (which ends at the end of `text`): its
/// start, its zone group and whether the zone's minute group matched.
fn time_zone_match(text: &str) -> Option<(usize, Option<&str>, bool)> {
    let bytes = text.as_bytes();
    let digits = |at: usize, n: usize| {
        bytes
            .get(at..at + n)
            .is_some_and(|d| d.iter().all(u8::is_ascii_digit))
    };
    for start in 0..bytes.len() {
        if !(digits(start, 2)
            && bytes.get(start + 2) == Some(&b':')
            && digits(start + 3, 2)
            && bytes.get(start + 5) == Some(&b':')
            && digits(start + 6, 2))
        {
            continue;
        }
        let mut at = start + 8;
        if bytes.get(at) == Some(&b'.') && digits(at + 1, 1) {
            at += 1;
            while bytes.get(at).is_some_and(u8::is_ascii_digit) {
                at += 1;
            }
        }
        let zone_start = at;
        let rest = &bytes[at..];
        let (zone, minutes) = match rest {
            [] => (None, false),
            [b'Z'] => (Some(&text[zone_start..]), false),
            [b'+' | b'-', a, b] if a.is_ascii_digit() && b.is_ascii_digit() => {
                (Some(&text[zone_start..]), false)
            }
            [b'+' | b'-', a, b, c, d] if [a, b, c, d].iter().all(|x| x.is_ascii_digit()) => {
                (Some(&text[zone_start..]), true)
            }
            [b'+' | b'-', a, b, b':', c, d] if [a, b, c, d].iter().all(|x| x.is_ascii_digit()) => {
                (Some(&text[zone_start..]), true)
            }
            _ => continue,
        };
        return Some((start, zone, minutes));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_date_times_as_the_data_mapper() {
        assert_eq!(
            normalize_date_time("2024-01-02T03:04:05.678+00:00"),
            "2024-01-02T03:04:05.678+00:00"
        );
        assert_eq!(normalize_date_time("2024-01-02"), "2024-01-02T00:00:00Z");
        assert_eq!(
            normalize_date_time("2024-01-02 03:04:05"),
            "2024-01-02T03:04:05Z"
        );
        assert_eq!(
            normalize_date_time("2024-01-02 03:04:05+02"),
            "2024-01-02T03:04:05+02:00"
        );
        assert_eq!(normalize_date_time("03:04:05"), "1970-01-01T03:04:05Z");
    }

    #[test]
    fn renders_numbered_placeholders_and_tuples() {
        let plan: J = serde_json::from_str(
            r#"{"type":"templateSql","fragments":[{"type":"stringChunk","chunk":"SELECT 1 WHERE a IN "},{"type":"parameterTuple","itemPrefix":"","itemSeparator":",","itemSuffix":""},{"type":"stringChunk","chunk":" OFFSET "},{"type":"parameter"}],"args":[{"prisma__type":"param","prisma__value":{"name":"%1","type":"String"}},"0"],"argTypes":[{"arity":"scalar","scalarType":"string","dbType":"TEXT"},{"arity":"scalar","scalarType":"bigint","dbType":null}],"placeholderFormat":{"prefix":"$","hasNumbering":true},"chunkable":false}"#,
        )
        .unwrap();
        let mut scope = Scope::new();
        scope.insert("%1".into(), json!(["a", "b", "c"]));
        let gens = Generators::default();
        let query = render(&plan, &scope, &gens).unwrap();
        assert_eq!(query.sql, "SELECT 1 WHERE a IN ($1,$2,$3) OFFSET $4");
        assert_eq!(
            query.args,
            vec![json!("a"), json!("b"), json!("c"), json!("0")]
        );
        assert_eq!(query.arg_types.len(), 4);
        scope.insert("%1".into(), json!([]));
        assert_eq!(
            render(&plan, &scope, &gens).unwrap().sql,
            "SELECT 1 WHERE a IN (NULL) OFFSET $1"
        );
    }
}
