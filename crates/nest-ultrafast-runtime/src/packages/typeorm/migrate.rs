//! `migrationsRun: true`: TypeORM's `MigrationExecutor.executePendingMigrations()` at
//! startup (1.1.3 and 0.3.31) for the migration classes the build read (`migrations:
//! [Class, join(__dirname, '<glob>')]`, frontend/lib/packages/typeorm.mjs): their names,
//! timestamps and the SQL of their `up()` (`await queryRunner.query('<SQL>')` only).
//!
//! On one query runner: whether the `migrations` table exists (`information_schema`),
//! `CREATE TABLE "migrations"` when not, the executed migrations (`SELECT * FROM
//! "migrations" "migrations" ORDER BY "id" DESC`), then, when some are pending (by
//! name, sorted by timestamp), one transaction (`migrationsTransactionMode` `all`) that
//! runs each pending migration's statements and records it (`INSERT INTO
//! "migrations"("timestamp", "name") VALUES ($1, $2)`). A failing migration rolls back
//! and is a startup refusal: @nestjs/typeorm would log it with its stack and retry.

use std::sync::Arc;

use crate::{
    exception::Thrown,
    js::{self, JsString, Object, Value},
    pg::{Connection, Param, Pool, QueryError},
};

fn refuse(what: impl Into<String>) -> Thrown {
    Thrown::unsupported(what.into())
}

/// A migration class: `name` (its `name` field, else the class name), the timestamp
/// TypeORM parses from the name's last 13 characters, and its `up()` statements.
#[derive(Debug, Clone)]
pub struct Migration {
    pub name: String,
    pub timestamp: f64,
    pub queries: Vec<String>,
}

/// What stands for migrations where the application lists them.
const MIGRATIONS: &str = "\u{0}typeorm migrations";

/// The value of a `migrations` entry: the JSON the build wrote.
pub fn value(json: &str) -> Value {
    let mut object = Object::instance_of(MIGRATIONS);
    object.set(JsString::from("json"), Value::str(json));
    Value::from_object(object)
}

/// The migrations a `migrations` entry stands for, or `None` for another value.
pub fn of(value: &Value) -> Result<Option<Vec<Migration>>, Thrown> {
    let json = match value {
        Value::Object(object) => {
            let object = object.borrow();
            if object.class_name() != Some(MIGRATIONS) {
                return Ok(None);
            }
            match object.get(&JsString::from("json")) {
                Some(Value::String(text)) => text.clone(),
                _ => return Ok(None),
            }
        }
        _ => return Ok(None),
    };
    let list = js::json::parse(&json).map_err(|_| refuse("migrations that are no JSON"))?;
    let Value::Array(items) = list else {
        return Err(refuse("migrations that are no list"));
    };
    let items = items.borrow().clone();
    let mut migrations = Vec::new();
    for item in &items {
        let name = match js::get(item, "name")? {
            Value::String(s) => s.to_string_lossy(),
            _ => return Err(refuse("a migration without a name")),
        };
        let Value::Number(timestamp) = js::get(item, "timestamp")? else {
            return Err(refuse("a migration without a timestamp"));
        };
        let mut queries = Vec::new();
        if let Value::Array(list) = js::get(item, "queries")? {
            for query in list.borrow().iter() {
                match query {
                    Value::String(s) => queries.push(s.to_string_lossy()),
                    _ => return Err(refuse("a migration query that is no string")),
                }
            }
        }
        migrations.push(Migration {
            name,
            timestamp,
            queries,
        });
    }
    Ok(Some(migrations))
}

/// `checkForDuplicateMigrations()` and the order `getMigrations()` sorts them in (an
/// equal timestamp would leave the order to the glob's file order: refused).
pub fn check(migrations: &mut [Migration]) -> Result<(), Thrown> {
    migrations.sort_by(|a, b| a.timestamp.total_cmp(&b.timestamp));
    for (i, a) in migrations.iter().enumerate() {
        for b in &migrations[i + 1..] {
            if a.name == b.name {
                return Err(refuse(format!(
                    "the migration `{}` listed twice (TypeORM throws: duplicate migrations)",
                    a.name
                )));
            }
            if a.timestamp == b.timestamp {
                return Err(refuse(format!(
                    "the migrations `{}` and `{}` with the same timestamp (their order would follow the files' order)",
                    a.name, b.name
                )));
            }
        }
    }
    Ok(())
}

const CREATE_TABLE: &str = "CREATE TABLE \"migrations\" (\"id\" SERIAL NOT NULL, \"timestamp\" bigint NOT NULL, \"name\" character varying NOT NULL, CONSTRAINT \"PK_8c82d7f526340ab734260ea46be\" PRIMARY KEY (\"id\"))";

/// Runs the pending migrations on one pooled connection (`schema`: the
/// `current_schema()` TypeORM read at startup; `legacy`: TypeORM 0.3.x).
pub async fn run(
    pool: &Arc<Pool>,
    schema: &str,
    legacy: bool,
    migrations: &[Migration],
) -> Result<(), QueryError> {
    let mut connection = pool.connect().await?;
    let result = steps(&mut connection, schema, legacy, migrations).await;
    let broken = matches!(result, Err(QueryError::Io(_)));
    pool.release(connection, broken);
    result
}

async fn steps(
    connection: &mut Connection,
    schema: &str,
    legacy: bool,
    migrations: &[Migration],
) -> Result<(), QueryError> {
    // `queryRunner.hasTable()`: 0.3.x writes the names into the statement unescaped.
    let found = if legacy {
        if schema.contains('\'') {
            return Err(QueryError::Unsupported(format!(
                "the schema `{schema}`, which TypeORM 0.3 writes into its statement unescaped"
            )));
        }
        connection
            .simple(&format!(
                "SELECT * FROM \"information_schema\".\"tables\" WHERE \"table_schema\" = '{schema}' AND \"table_name\" = 'migrations'"
            ))
            .await?
    } else {
        connection
            .extended(
                "SELECT * FROM \"information_schema\".\"tables\" WHERE \"table_schema\" = $1 AND \"table_name\" = $2",
                &[Param::Text(schema.to_owned()), Param::Text("migrations".to_owned())],
            )
            .await?
    };
    if found.first().is_none_or(|r| r.rows.is_empty()) {
        connection.simple(CREATE_TABLE).await?;
    }
    let executed = connection
        .simple("SELECT * FROM \"migrations\" \"migrations\" ORDER BY \"id\" DESC")
        .await?;
    let mut names = Vec::new();
    if let Some(result) = executed.first()
        && let Some(column) = result.fields.iter().position(|(name, _)| name == "name")
    {
        for row in &result.rows {
            if let Some(Some(bytes)) = row.get(column) {
                names.push(String::from_utf8_lossy(bytes).into_owned());
            }
        }
    }
    let pending: Vec<&Migration> = migrations
        .iter()
        .filter(|m| !names.contains(&m.name))
        .collect();
    if pending.is_empty() {
        return Ok(());
    }
    connection.simple("START TRANSACTION").await?;
    for migration in pending {
        let mut ran = Ok(());
        for query in &migration.queries {
            if let Err(error) = connection.simple(query).await {
                ran = Err(error);
                break;
            }
        }
        if ran.is_ok() {
            ran = connection
                .extended(
                    "INSERT INTO \"migrations\"(\"timestamp\", \"name\") VALUES ($1, $2)",
                    &[
                        Param::Text(js::number::to_string(migration.timestamp)),
                        Param::Text(migration.name.clone()),
                    ],
                )
                .await
                .map(|_| ());
        }
        if let Err(error) = ran {
            if !matches!(error, QueryError::Io(_)) {
                let _ = connection.simple("ROLLBACK").await;
            }
            return Err(error);
        }
    }
    connection.simple("COMMIT").await?;
    Ok(())
}
