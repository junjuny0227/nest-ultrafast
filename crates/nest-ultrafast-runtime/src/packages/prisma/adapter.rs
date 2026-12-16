//! `@prisma/adapter-pg` 7.10.1 on the runtime's Postgres client: every statement is
//! `pool.query({ text, values, rowMode: 'array', types })` (one pooled connection per
//! statement, as pg-pool's `query`) or, in a transaction, `client.query(...)` on the
//! connection `startTransaction()` took (`BEGIN` first), with the adapter's argument
//! mapping (`mapArg`) and
//! its text parsers (`customParsers`: numeric, date/time and json columns stay strings,
//! timestamps get a `+00:00` offset), falling back to pg-types for the other columns.

use std::sync::Arc;

use serde_json::Value as J;

use super::plan::{DATE, Failure, Pending, Queryable, ResultSet, SqlQuery};
use crate::Value;
use crate::pg::{Connection, Param, Pool, QueryError, Results};

/// adapter-pg's queryable over a pool (`PrismaPgAdapter`), or a transaction on one of
/// its connections (`PgTransaction`).
pub struct PgQueryable {
    pub pool: Arc<Pool>,
    /// The connection of a transaction: statements wait for it in the order they were
    /// sent, as on node-pg's query queue (a fair lock); `None` once released.
    transaction: Option<tokio::sync::Mutex<Held>>,
}

struct Held {
    connection: Option<Connection>,
    broken: bool,
}

impl PgQueryable {
    pub fn new(pool: Arc<Pool>) -> PgQueryable {
        PgQueryable {
            pool,
            transaction: None,
        }
    }
}

impl Queryable for PgQueryable {
    fn query_raw(&self, query: SqlQuery) -> Pending<'_, ResultSet> {
        Box::pin(async move {
            let results = self.perform(&query).await?;
            result_set(results)
        })
    }

    fn execute_raw(&self, query: SqlQuery) -> Pending<'_, f64> {
        Box::pin(async move { Ok(self.perform(&query).await?.row_count.unwrap_or(0.0)) })
    }

    fn begin(&self) -> Pending<'_, Option<Box<dyn Queryable>>> {
        Box::pin(async move {
            if self.transaction.is_some() {
                return Ok(None);
            }
            // `startTransaction()`: `pool.connect()`, then `executeRaw(BEGIN)` on it (no
            // values: a simple `Query`); a failed BEGIN releases the connection as broken.
            let mut connection = self.pool.connect().await.map_err(Failure::Database)?;
            if let Err(error) = connection.simple("BEGIN").await {
                // `conn.release(error)`.
                let works = matches!(error, QueryError::Db(_));
                self.pool.destroy(connection, works);
                return Err(Failure::Database(error));
            }
            Ok(Some(Box::new(PgQueryable {
                pool: Arc::clone(&self.pool),
                transaction: Some(tokio::sync::Mutex::new(Held {
                    connection: Some(connection),
                    broken: false,
                })),
            }) as Box<dyn Queryable>))
        })
    }

    fn release(&self) {
        if let Some(held) = &self.transaction
            && let Ok(mut held) = held.try_lock()
            && let Some(connection) = held.connection.take()
        {
            self.pool.release(connection, held.broken);
        }
    }
}

impl PgQueryable {
    /// adapter-pg's `startTransaction(isolationLevel)` for an interactive transaction:
    /// `pool.connect()`, `BEGIN` and, with an isolation level, `SET TRANSACTION
    /// ISOLATION LEVEL <level>` on it (simple queries: no values); a failed statement
    /// releases the connection with its error.
    pub async fn start(pool: Arc<Pool>, isolation: Option<&str>) -> Result<PgQueryable, Failure> {
        let mut connection = pool.connect().await.map_err(Failure::Database)?;
        let statements = std::iter::once("BEGIN".to_owned())
            .chain(isolation.map(|level| format!("SET TRANSACTION ISOLATION LEVEL {level}")));
        for sql in statements {
            if let Err(error) = connection.simple(&sql).await {
                let works = matches!(error, QueryError::Db(_));
                pool.destroy(connection, works);
                return Err(Failure::Database(error));
            }
        }
        Ok(PgQueryable {
            pool,
            transaction: Some(tokio::sync::Mutex::new(Held {
                connection: Some(connection),
                broken: false,
            })),
        })
    }

    /// The transaction manager's `COMMIT` or `ROLLBACK` (`executeRaw`, after the
    /// statements sent before it), then `commit()` / `rollback()`: the connection goes
    /// back to the pool, also when the statement failed.
    pub async fn finish(&self, sql: &str) -> Result<(), Failure> {
        let query = SqlQuery {
            sql: sql.to_owned(),
            args: Vec::new(),
            arg_types: Vec::new(),
        };
        let result = self.execute_raw(query).await.map(|_| ());
        self.release();
        result
    }

    /// `performIO(query)`.
    async fn perform(&self, query: &SqlQuery) -> Result<Results, Failure> {
        let params = query
            .args
            .iter()
            .enumerate()
            .map(|(i, arg)| map_arg(arg, query.arg_types.get(i).unwrap_or(&J::Null)))
            .collect::<Result<Vec<_>, _>>()?;
        // node-pg sends a query without values as one simple `Query`.
        let result = if let Some(held) = &self.transaction {
            let mut held = held.lock().await;
            let Some(connection) = held.connection.as_mut() else {
                return Err(Failure::Other("Transaction already closed".into()));
            };
            let result = if params.is_empty() {
                connection.simple(&query.sql).await
            } else {
                connection.extended(&query.sql, &params).await
            };
            held.broken |= matches!(result, Err(QueryError::Io(_)));
            result
        } else {
            let mut connection = self.pool.connect().await.map_err(Failure::Database)?;
            let result = if params.is_empty() {
                connection.simple(&query.sql).await
            } else {
                connection.extended(&query.sql, &params).await
            };
            // pg-pool's `query()` releases with the error: a connection whose statement
            // failed leaves the pool (`Terminate`), the next statement opens another.
            match &result {
                Ok(_) => self.pool.release(connection, false),
                Err(error) => self
                    .pool
                    .destroy(connection, matches!(error, QueryError::Db(_))),
            }
            result
        };
        let mut results = result.map_err(Failure::Database)?;
        if results.len() != 1 {
            return Err(Failure::Unsupported(
                "a Prisma statement that returns several results".into(),
            ));
        }
        Ok(results.remove(0))
    }
}

/// `mapArg(arg, argType)` followed by node-pg's `prepareValue`.
fn map_arg(arg: &J, arg_type: &J) -> Result<Param, Failure> {
    let scalar = arg_type["scalarType"].as_str().unwrap_or_default();
    let time = match arg {
        J::Null => return Ok(Param::Null),
        J::Array(_) => {
            return Err(Failure::Unsupported("Prisma list arguments".into()));
        }
        J::Object(object) => match object.get(DATE) {
            Some(time) => Some(time.as_f64().unwrap_or(f64::NAN)),
            None => {
                return Err(Failure::Unsupported("a Prisma object argument".into()));
            }
        },
        J::String(text) if scalar == "datetime" => Some(
            crate::js::date::parse_value(text)
                .map_err(|_| Failure::Unsupported(format!("the Prisma DateTime value {text:?}")))?,
        ),
        J::String(_) if scalar == "bytes" => {
            return Err(Failure::Unsupported("Prisma Bytes arguments".into()));
        }
        _ => None,
    };
    if let Some(time) = time {
        if !time.is_finite() {
            return Err(Failure::Unsupported(
                "an invalid Date as a Prisma argument".into(),
            ));
        }
        let text = match arg_type["dbType"].as_str() {
            Some("TIME" | "TIMETZ") => format_time(time),
            Some("DATE") => format_date(time),
            _ => format!("{} {}", format_date(time), format_time(time)),
        };
        return Ok(Param::Text(text));
    }
    Ok(Param::Text(match arg {
        J::Bool(b) => if *b { "true" } else { "false" }.to_owned(),
        J::Number(n) => crate::js::number::to_string(n.as_f64().unwrap_or(f64::NAN)),
        J::String(text) => text.clone(),
        _ => {
            return Err(Failure::Unsupported(
                "a Prisma argument of this type".into(),
            ));
        }
    }))
}

fn pad(n: i64, width: usize) -> String {
    format!("{n:0width$}")
}

/// `formatDate(date)`: `YYYY-MM-DD` in UTC.
fn format_date(time: f64) -> String {
    let f = crate::js::date::fields(time);
    format!(
        "{}-{}-{}",
        pad(f.year, 4),
        pad(f.month + 1, 2),
        pad(f.date, 2)
    )
}

/// `formatTime(date)`: `HH:MM:SS[.mmm]` in UTC, milliseconds only when not zero.
fn format_time(time: f64) -> String {
    let f = crate::js::date::fields(time);
    let mut text = format!(
        "{}:{}:{}",
        pad(f.hour, 2),
        pad(f.minute, 2),
        pad(f.second, 2)
    );
    if f.millis != 0 {
        text.push_str(&format!(".{:03}", f.millis));
    }
    text
}

/// The rows of one result as adapter-pg returns them (`rowMode: 'array'`).
fn result_set(results: Results) -> Result<ResultSet, Failure> {
    let columns = results
        .fields
        .iter()
        .map(|(name, _)| name.clone())
        .collect();
    let oids = results.fields.iter().map(|(_, oid)| *oid).collect();
    let mut rows = Vec::with_capacity(results.rows.len());
    for row in &results.rows {
        let mut values = Vec::with_capacity(row.len());
        for (cell, (_, oid)) in row.iter().zip(&results.fields) {
            values.push(match cell {
                None => J::Null,
                Some(raw) => parse(*oid, raw)?,
            });
        }
        rows.push(values);
    }
    Ok(ResultSet {
        columns,
        oids,
        rows,
    })
}

/// One text-format value: adapter-pg's `customParsers`, else pg-types' parser.
fn parse(oid: u32, raw: &[u8]) -> Result<J, Failure> {
    let text = String::from_utf8_lossy(raw).into_owned();
    Ok(match oid {
        // numeric, date, time, json, jsonb: the text itself.
        1700 | 1082 | 1083 | 114 | 3802 => J::String(text),
        // timetz: the offset dropped.
        1266 => J::String(strip_offset(&text).to_owned()),
        // timestamp: `replace(' ', 'T') + '+00:00'`.
        1114 => J::String(format!("{}+00:00", text.replacen(' ', "T", 1))),
        // timestamptz: `replace(' ', 'T')`, the offset replaced by `+00:00`.
        1184 => {
            let text = text.replacen(' ', "T", 1);
            J::String(format!("{}+00:00", strip_offset(&text)))
        }
        // money: the first character dropped.
        790 => J::String(text.chars().skip(1).collect()),
        // bytea: pg-types' `parseBytea` of the hex format (`\x...`) into a `Buffer`.
        17 => match text.strip_prefix("\\x").and_then(super::records::hex) {
            Some(bytes) => serde_json::json!({ super::plan::BYTES: bytes }),
            None => {
                return Err(Failure::Unsupported(
                    "a Postgres bytea value in the escape format through Prisma".into(),
                ));
            }
        },
        1231 | 1183 | 1182 | 1115 | 1185 | 791 | 199 | 3807 | 1001 | 1561 | 1563 | 143 => {
            return Err(Failure::Unsupported(format!(
                "reading a Postgres column of type oid {oid} through Prisma (arrays are not supported yet)"
            )));
        }
        _ => {
            let value = crate::pg::types::parse(oid, raw).map_err(|_| {
                Failure::Unsupported(format!(
                    "reading a Postgres column of type oid {oid} through Prisma"
                ))
            })?;
            match value {
                Value::Null | Value::Undefined => J::Null,
                Value::Bool(b) => J::Bool(b),
                Value::Number(x) => super::js_number(x),
                Value::String(s) => J::String(s.to_string_lossy()),
                _ => {
                    return Err(Failure::Unsupported(format!(
                        "reading a Postgres column of type oid {oid} through Prisma"
                    )));
                }
            }
        }
    })
}

/// `text.replace(/[+-]\d{2}(:\d{2})?$/, '')`.
fn strip_offset(text: &str) -> &str {
    let bytes = text.as_bytes();
    let n = bytes.len();
    let digits = |range: std::ops::Range<usize>| bytes[range].iter().all(u8::is_ascii_digit);
    if n >= 6
        && matches!(bytes[n - 6], b'+' | b'-')
        && digits(n - 5..n - 3)
        && bytes[n - 3] == b':'
        && digits(n - 2..n)
    {
        return &text[..n - 6];
    }
    if n >= 3 && matches!(bytes[n - 3], b'+' | b'-') && digits(n - 2..n) {
        return &text[..n - 3];
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn maps_dates_as_adapter_pg() {
        let time = crate::js::date::parse_value("2024-01-02T03:04:05.678Z").unwrap();
        let date = json!({ DATE: time });
        let any = json!({"arity": "scalar", "scalarType": "datetime", "dbType": "TIMESTAMP(3)"});
        assert_eq!(
            map_arg(&date, &any).unwrap(),
            Param::Text("2024-01-02 03:04:05.678".into())
        );
        let whole = json!({ DATE: crate::js::date::parse_value("2024-01-02T03:04:05Z").unwrap() });
        assert_eq!(
            map_arg(&whole, &any).unwrap(),
            Param::Text("2024-01-02 03:04:05".into())
        );
        let day = json!({"arity": "scalar", "scalarType": "datetime", "dbType": "DATE"});
        assert_eq!(
            map_arg(&date, &day).unwrap(),
            Param::Text("2024-01-02".into())
        );
        let int = json!({"arity": "scalar", "scalarType": "int", "dbType": null});
        assert_eq!(map_arg(&json!(10), &int).unwrap(), Param::Text("10".into()));
        assert_eq!(
            map_arg(&json!(1.5), &int).unwrap(),
            Param::Text("1.5".into())
        );
    }

    #[test]
    fn parses_columns_as_adapter_pg() {
        assert_eq!(
            parse(1184, b"2024-01-02 03:04:05.678+00").unwrap(),
            json!("2024-01-02T03:04:05.678+00:00")
        );
        assert_eq!(
            parse(1114, b"2024-01-02 03:04:05.678").unwrap(),
            json!("2024-01-02T03:04:05.678+00:00")
        );
        assert_eq!(parse(1266, b"03:04:05+02").unwrap(), json!("03:04:05"));
        assert_eq!(parse(1700, b"12.50").unwrap(), json!("12.50"));
        assert_eq!(parse(3802, br#"{"a": 1}"#).unwrap(), json!(r#"{"a": 1}"#));
        assert_eq!(parse(23, b"42").unwrap(), json!(42));
        assert_eq!(
            parse(20, b"9007199254740993").unwrap(),
            json!("9007199254740993")
        );
        assert_eq!(parse(16, b"t").unwrap(), json!(true));
        assert_eq!(parse(701, b"1.25").unwrap(), json!(1.25));
    }
}
