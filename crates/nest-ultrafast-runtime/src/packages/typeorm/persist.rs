//! The write methods of `Repository` (TypeORM 1.1.3 and 0.3.31 on the postgres
//! driver): `create()`/`merge()` (`PlainObjectToNewEntityTransformer`), `save()`
//! (`EntityPersistExecutor` with `SubjectDatabaseEntityLoader`,
//! `SubjectChangedColumnsComputer` and `SubjectExecutor` for one entity without
//! cascades), and `insert()`/`update()`/`delete()` (the query builders, no
//! transaction).
//!
//! **`save(entity)`**: a query runner takes one pooled connection on its first
//! statement and keeps it until the end. When the entity has its primary key, the row is
//! loaded first (`SELECT <every column> FROM "t" "Alias" WHERE "Alias"."pk" = $1`);
//! the columns whose value is not `undefined` and differs from the loaded row's (dates
//! compared as UTC text, json deep-compared) are the changes. Without a row TypeORM
//! inserts, with changes it updates, else nothing runs. Writes run between `START
//! TRANSACTION` and `COMMIT` (`ROLLBACK` and the error on failure): `INSERT INTO
//! "t"(<every column but increment-generated ones>) VALUES (<$n, or DEFAULT for
//! undefined>) RETURNING <generated, default and date columns>`, or `UPDATE "t" SET
//! <changed> [, "updated" = CURRENT_TIMESTAMP] WHERE "pk" = $n [RETURNING "updated"]`.
//! Afterwards nullable columns left `undefined` become `null` and the returned values
//! are merged into the entity, which `save()` resolves to.
//!
//! Values are written as `preparePersistentValue()` makes them: a `design:type`
//! Boolean column as 1/0, json as `JSON.stringify()`, a Date of a `date` column as its
//! local date. Relations holding a value (cascades, relation updates) are refused, as
//! are arrays of entities and save/insert options.

use std::sync::{
    Arc, Mutex, PoisonError,
    atomic::{AtomicBool, Ordering},
};

use crate::{
    Outcome,
    exception::Thrown,
    io,
    js::{self, JsString, Object, Value, date, json, number, objects, promise::Promise},
    pg::{self, Connection, Pool, QueryError, Results},
};

use super::{
    entity::{self, Column, Entity, hydrated, zeroless},
    find::{self, Where, escape},
    query_failed, rows,
};

fn refuse(what: impl Into<String>) -> Thrown {
    Thrown::unsupported(what.into())
}

/// A promise rejected with `thrown`.
fn rejected(thrown: Thrown) -> Value {
    js::async_fn(async move { Err(thrown) })
}

type Slot<T> = Arc<Mutex<Option<T>>>;

fn take<T>(slot: &Slot<T>) -> Option<T> {
    slot.lock().unwrap_or_else(PoisonError::into_inner).take()
}

fn put<T>(slot: &Slot<T>, value: T) {
    *slot.lock().unwrap_or_else(PoisonError::into_inner) = Some(value);
}

/// `PostgresQueryRunner`: one pooled connection, taken by the first query and kept
/// until [`Runner::release`].
pub(super) struct Runner {
    pool: Arc<Pool>,
    connection: Slot<Connection>,
    broken: Arc<AtomicBool>,
}

impl Runner {
    pub(super) fn new(pool: &Arc<Pool>) -> Runner {
        Runner {
            pool: Arc::clone(pool),
            connection: Arc::new(Mutex::new(None)),
            broken: Arc::new(AtomicBool::new(false)),
        }
    }

    /// One statement as node-pg sends it (simple protocol without parameters), awaited
    /// like TypeORM's `await queryRunner.query()`; a failure is a `QueryFailedError`.
    pub(super) async fn query(
        &self,
        text: String,
        params: Vec<Value>,
    ) -> Result<Vec<Results>, Thrown> {
        let params = params
            .iter()
            .map(pg::types::prepare)
            .collect::<Result<Vec<_>, Thrown>>()?;
        let pool = Arc::clone(&self.pool);
        let slot = Arc::clone(&self.connection);
        let broken = Arc::clone(&self.broken);
        let out: Slot<Result<Vec<Results>, QueryError>> = Arc::new(Mutex::new(None));
        let done = Arc::clone(&out);
        let promise = Promise::pending();
        let settle = Arc::clone(&promise);
        io::spawn(
            async move {
                let mut connection = match take(&slot) {
                    Some(connection) => connection,
                    None => pool.connect().await?,
                };
                let result = if text.is_empty() || params.is_empty() {
                    connection.simple(&text).await
                } else {
                    connection.extended(&text, &params).await
                };
                if matches!(result, Err(QueryError::Io(_))) {
                    broken.store(true, Ordering::SeqCst);
                }
                put(&slot, connection);
                result
            },
            move |result| {
                put(&done, result);
                settle.settle(Ok(Value::Undefined));
            },
        );
        js::await_value(Value::Promise(promise)).await?;
        take(&out)
            .unwrap_or_else(|| Err(QueryError::Io("no result".into())))
            .map_err(query_failed)
    }

    /// `queryRunner.release()`: the connection back to the pool.
    pub(super) fn release(&self) {
        if let Some(connection) = take(&self.connection) {
            self.pool
                .release(connection, self.broken.load(Ordering::SeqCst));
        }
    }
}

fn is_timestamp(column: &Column) -> bool {
    matches!(
        column.kind.as_str(),
        "timestamp" | "timestamptz" | "timestamp with time zone" | "timestamp without time zone"
    )
}

fn is_json(column: &Column) -> bool {
    matches!(column.kind.as_str(), "json" | "jsonb")
}

/// `DateUtils.mixedDateToDateString(value)`: a Date's local date.
fn date_string(value: &Value) -> Result<Value, Thrown> {
    match value.date_value() {
        Some(time) if time.is_nan() => Err(refuse("an invalid Date written to a `date` column")),
        Some(time) => {
            let f = date::fields(date::local_time(time)?);
            Ok(Value::str(&format!(
                "{}-{}-{}",
                zeroless(f.year, 4),
                zeroless(f.month + 1, 2),
                zeroless(f.date, 2)
            )))
        }
        None => Ok(value.clone()),
    }
}

/// `DateUtils.mixedDateToUtcDatetimeString(value)`: strings through `new Date()`.
fn utc_datetime_string(value: &Value) -> Result<Value, Thrown> {
    let time = match value {
        Value::String(text) => date::parse_value(&text.to_string_lossy())?,
        other => match other.date_value() {
            Some(time) => time,
            None => return Ok(value.clone()),
        },
    };
    if time.is_nan() {
        return Err(refuse("an invalid date compared by `save()`"));
    }
    let f = date::fields(time);
    let ms = f.millis;
    let millis = if ms < 10 {
        format!("00{ms}")
    } else if ms < 100 {
        format!("0{ms}")
    } else {
        ms.to_string()
    };
    Ok(Value::str(&format!(
        "{}-{}-{} {}:{}:{}.{millis}",
        zeroless(f.year, 4),
        zeroless(f.month + 1, 2),
        zeroless(f.date, 2),
        zeroless(f.hour, 2),
        zeroless(f.minute, 2),
        zeroless(f.second, 2)
    )))
}

/// `driver.preparePersistentValue(value, column)` for the column types the build reads.
pub(super) fn persistent(value: Value, column: &Column) -> Result<Value, Thrown> {
    if value.is_nullish() {
        return Ok(value);
    }
    if column.js_boolean {
        return Ok(Value::Number(if matches!(value, Value::Bool(true)) {
            1.0
        } else {
            0.0
        }));
    }
    if column.kind == "date" {
        return date_string(&value);
    }
    if is_timestamp(column) {
        if matches!(value, Value::String(_)) {
            return Err(refuse(format!(
                "a string written to the timestamp column `{}` (TypeORM parses it with dayjs)",
                column.property
            )));
        }
        return Ok(value);
    }
    if is_json(column) {
        return Ok(match json::stringify(&value).map_err(Thrown::from)? {
            Some(text) => Value::String(text),
            None => Value::Undefined,
        });
    }
    Ok(value)
}

fn type_of(value: &Value) -> &'static str {
    match value {
        Value::Undefined => "undefined",
        Value::Bool(_) => "boolean",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        _ => "object",
    }
}

/// `OrmUtils.deepCompare(x, y)` (`compare2Objects`) for JSON values.
fn deep_equal(x: &Value, y: &Value, depth: usize) -> Result<bool, Thrown> {
    if depth > 64 {
        return Err(refuse("a json value nested too deeply for `save()`"));
    }
    if let (Value::Number(a), Value::Number(b)) = (x, y) {
        // NaN and NaN; `toString()` of two numbers.
        return Ok((a.is_nan() && b.is_nan()) || number::to_string(*a) == number::to_string(*b));
    }
    if x.strict_equals(y) {
        return Ok(true);
    }
    if x.is_nullish() || y.is_nullish() {
        return Ok(false);
    }
    if let (Value::String(a), Value::String(b)) = (x, y) {
        return Ok(a == b);
    }
    let plain = |v: &Value| match v {
        Value::Array(_) => Some(true),
        Value::Object(object) => {
            let object = object.borrow();
            (object.is_plain() && object.class_name().is_none()).then_some(false)
        }
        _ => None,
    };
    let (Some(a), Some(b)) = (plain(x), plain(y)) else {
        if x.is_object() && y.is_object() {
            return Err(refuse(
                "comparing json values that are no plain objects or arrays",
            ));
        }
        return Ok(false);
    };
    // `x.constructor !== y.constructor`
    if a != b {
        return Ok(false);
    }
    let xs = objects::own_entries(x)?;
    let ys = objects::own_entries(y)?;
    let find = |list: &[(JsString, Value)], key: &JsString| {
        list.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone())
    };
    for (key, value) in &ys {
        match find(&xs, key) {
            Some(other) if type_of(&other) == type_of(value) => {}
            _ => return Ok(false),
        }
    }
    for (key, value) in &xs {
        let Some(other) = find(&ys, key) else {
            return Ok(false);
        };
        if type_of(&other) != type_of(value) {
            return Ok(false);
        }
        if type_of(value) == "object" {
            if !deep_equal(value, &other, depth + 1)? {
                return Ok(false);
            }
        } else if !value.strict_equals(&other) {
            return Ok(false);
        }
    }
    Ok(true)
}

/// `SubjectChangedColumnsComputer`: whether a column's value differs from the loaded
/// row's.
fn changed(column: &Column, value: &Value, loaded: &Value) -> Result<bool, Thrown> {
    let (mut a, mut b) = (value.clone(), loaded.clone());
    if !a.is_nullish() && !b.is_nullish() {
        if column.kind == "date" {
            a = date_string(&a)?;
            b = date_string(&b)?;
        } else if is_timestamp(column) {
            a = utc_datetime_string(&a)?;
            b = utc_datetime_string(&b)?;
        } else if is_json(column) {
            return Ok(!deep_equal(&a, &b, 0)?);
        }
    }
    Ok(!a.strict_equals(&b))
}

/// A new instance of the entity class (`metadata.create()`: `new Entity()`).
fn instance(entity: &Entity) -> Result<Value, Thrown> {
    if entity.initialized {
        return Err(refuse(format!(
            "creating an instance of `{}`, whose fields have initializers (not supported yet)",
            entity.name
        )));
    }
    let mut object = Object::instance_of(&entity.name);
    if entity.define_fields {
        for field in &entity.fields {
            object.set(JsString::from(field.as_str()), Value::Undefined);
        }
    }
    Ok(Value::from_object(object))
}

/// The relation of `entity` that holds a value in `object`, if any.
pub(super) fn relation_with_value(
    entity: &Entity,
    object: &Value,
) -> Result<Option<String>, Thrown> {
    for relation in &entity.relations {
        if !matches!(js::get(object, &relation.property)?, Value::Undefined) {
            return Ok(Some(relation.property.clone()));
        }
    }
    Ok(None)
}

pub(super) fn refuse_relation(method: &str, relation: &str) -> Thrown {
    refuse(format!(
        "`{method}()` with a value in the relation `{relation}` (relation values and cascades are not supported yet)"
    ))
}

/// `PlainObjectToNewEntityTransformer.transform(target, source)`.
fn transform(entity: &Entity, target: &Value, source: &Value, method: &str) -> Result<(), Thrown> {
    if !matches!(source, Value::Object(_)) {
        return Err(refuse(format!("`{method}()` of a value that is no object")));
    }
    for column in entity.columns.iter().filter(|c| !c.virtual_column) {
        let value = js::get(source, &column.property)?;
        if !matches!(value, Value::Undefined) {
            js::set(target, &column.property, value)?;
        }
    }
    if let Some(relation) = relation_with_value(entity, source)? {
        return Err(refuse_relation(method, &relation));
    }
    Ok(())
}

/// `repository.create(plain?)`.
pub(super) fn create(entity: &Entity, plain: &Value) -> Outcome {
    match plain {
        Value::Undefined => instance(entity),
        Value::Array(_) => Err(refuse("`create()` of an array (not supported yet)")),
        _ => {
            let target = instance(entity)?;
            transform(entity, &target, plain, "create")?;
            Ok(target)
        }
    }
}

/// `repository.merge(target, ...sources)`.
pub(super) fn merge(entity: &Entity, args: &[Value]) -> Outcome {
    let target = args.first().cloned().unwrap_or(Value::Undefined);
    if !matches!(target, Value::Object(_)) {
        return Err(refuse("`merge()` into a value that is no object"));
    }
    for source in &args[1..] {
        transform(entity, &target, source, "merge")?;
    }
    Ok(target)
}

/// The columns an insert names (`getInsertedColumns()`: all but increment-generated).
pub(super) fn inserted(entity: &Entity) -> impl Iterator<Item = &Column> {
    entity
        .columns
        .iter()
        .filter(|c| c.generated.as_deref() != Some("increment"))
}

/// `INSERT INTO ... VALUES ... RETURNING ...` for one value set.
fn insert_statement(
    entity: &Entity,
    value_of: impl Fn(&Column) -> Result<Value, Thrown>,
) -> Result<(String, Vec<Value>), Thrown> {
    let table = escape(&entity.table)?;
    let mut names = Vec::new();
    let mut values = Vec::new();
    let mut params = Vec::new();
    for column in inserted(entity) {
        names.push(escape(&column.database)?);
        let value = if column.virtual_column {
            Value::Undefined
        } else {
            persistent(value_of(column)?, column)?
        };
        if matches!(value, Value::Undefined) {
            values.push("DEFAULT".to_owned());
        } else {
            params.push(value);
            values.push(format!("${}", params.len()));
        }
    }
    let mut text = if names.is_empty() {
        format!("INSERT INTO {table} DEFAULT VALUES")
    } else {
        format!(
            "INSERT INTO {table}({}) VALUES ({})",
            names.join(", "),
            values.join(", ")
        )
    };
    let returning = entity
        .columns
        .iter()
        .filter(|c| c.has_default || c.generated.is_some() || c.create_date || c.update_date)
        .map(|c| escape(&c.database))
        .collect::<Result<Vec<_>, _>>()?;
    if !returning.is_empty() {
        text.push_str(&format!(" RETURNING {}", returning.join(", ")));
    }
    Ok((text, params))
}

/// `driver.createGeneratedMap(metadata, row)`: the returned columns by property, as
/// `(column index, value)`; `hydrate` applies `prepareHydratedValue()` (`save()`).
fn generated_map(
    entity: &Entity,
    results: &[Results],
    hydrate: bool,
) -> Result<Vec<(usize, Value)>, Thrown> {
    match results.first() {
        Some(result) => generated_map_of_row(entity, result, 0, hydrate),
        None => Ok(Vec::new()),
    }
}

/// [`generated_map`] of row `index` of a result (none when there is no such row).
pub(super) fn generated_map_of_row(
    entity: &Entity,
    result: &Results,
    index: usize,
    hydrate: bool,
) -> Result<Vec<(usize, Value)>, Thrown> {
    let Some(row) = result.rows.get(index) else {
        return Ok(Vec::new());
    };
    let mut map = Vec::new();
    for ((name, oid), raw) in result.fields.iter().zip(row) {
        let Some(index) = entity.columns.iter().position(|c| &c.database == name) else {
            continue;
        };
        let value = match raw {
            None => Value::Null,
            Some(bytes) => pg::types::parse(*oid, bytes)?,
        };
        let value = if hydrate && !value.is_nullish() {
            hydrated(value, &entity.columns[index])
        } else {
            value
        };
        map.retain(|(i, _)| *i != index);
        map.push((index, value));
    }
    Ok(map)
}

/// `manager.merge(target, entity, generatedMap)`: values in column order.
pub(super) fn merge_generated(
    entity: &Entity,
    target: &Value,
    map: &[(usize, Value)],
) -> Result<(), Thrown> {
    for (index, column) in entity.columns.iter().enumerate() {
        if column.virtual_column {
            continue;
        }
        if let Some((_, value)) = map.iter().find(|(i, _)| *i == index)
            && !matches!(value, Value::Undefined)
        {
            js::set(target, &column.property, value.clone())?;
        }
    }
    Ok(())
}

pub(super) fn map_object(entity: &Entity, map: &[(usize, Value)]) -> Value {
    let mut object = Object::new();
    for (index, value) in map {
        object.set(
            JsString::from(entity.columns[*index].property.as_str()),
            value.clone(),
        );
    }
    Value::from_object(object)
}

fn single_primary<'a>(entity: &'a Entity, method: &str) -> Result<&'a Column, Thrown> {
    let mut primary = entity.primary();
    match (primary.next(), primary.next()) {
        (Some(i), None) => Ok(&entity.columns[i]),
        _ => Err(refuse(format!(
            "`{method}()` of an entity whose primary key has several columns (not supported yet)"
        ))),
    }
}

/// `whereInIds()` of one id: `Equal(id)` in TypeORM 1.x, `In([id])` in 0.3.x.
fn one_id(path: &str, parameter: &str, legacy: bool) -> String {
    if legacy {
        format!("{path} IN ({parameter})")
    } else {
        format!("{path} = {parameter}")
    }
}

/// `repository.save(entity)`.
pub(super) fn save(
    pool: &Arc<Pool>,
    entity: &Arc<Entity>,
    legacy: bool,
    target: Value,
    options: Value,
) -> Value {
    let checked = (|| -> Result<Value, Thrown> {
        if !matches!(options, Value::Undefined) {
            return Err(refuse("`save()` options (not supported yet)"));
        }
        match &target {
            Value::Object(_) => {}
            Value::Array(_) => {
                return Err(refuse(
                    "`save()` of an array of entities (not supported yet)",
                ));
            }
            _ => {
                return Err(refuse(
                    "`save()` of a value that is no entity (TypeORM rejects it with `MustBeEntityError`)",
                ));
            }
        }
        if let Some(relation) = relation_with_value(entity, &target)? {
            return Err(refuse_relation("save", &relation));
        }
        let primary = single_primary(entity, "save")?;
        let id = js::get(&target, &primary.property)?;
        if !id.is_nullish() && !matches!(id, Value::Number(_) | Value::String(_)) {
            return Err(refuse(
                "`save()` of an entity whose primary key is no string or number",
            ));
        }
        Ok(id)
    })();
    let id = match checked {
        Ok(id) => id,
        Err(thrown) => return rejected(thrown),
    };
    let pool = Arc::clone(pool);
    let entity = Arc::clone(entity);
    js::async_fn(async move {
        // `await Promise.resolve()` before anything runs.
        js::await_value(Value::Undefined).await?;
        let runner = Runner::new(&pool);
        let outcome = save_steps(&runner, &entity, legacy, &target, id).await;
        runner.release();
        outcome
    })
}

async fn save_steps(
    runner: &Runner,
    entity: &Entity,
    legacy: bool,
    target: &Value,
    id: Value,
) -> Outcome {
    let primary = single_primary(entity, "save")?;
    let alias = escape(&entity.name)?;
    // `SubjectDatabaseEntityLoader`: `whereInIds([id])`.
    let loaded = if id.is_nullish() {
        None
    } else {
        let mut select = Vec::new();
        for column in &entity.columns {
            select.push(format!(
                "{alias}.{} AS {}",
                escape(&column.database)?,
                escape(&find::alias_of(&entity.name, &column.database)?)?
            ));
        }
        let text = format!(
            "SELECT {} FROM {} {alias} WHERE {}",
            select.join(", "),
            escape(&entity.table)?,
            one_id(
                &format!("{alias}.{}", escape(&primary.database)?),
                "$1",
                legacy
            )
        );
        let results = runner.query(text, vec![id.clone()]).await?;
        let [result] = results.as_slice() else {
            return Err(refuse("a load statement with several results"));
        };
        let found = entity::hydrate(entity, None, result)?.into_iter().next();
        // `OrmUtils.compareIds()`: the loaded row's id must be the same value.
        match found {
            Some(row) if js::get(&row, &primary.property)?.strict_equals(&id) => Some(row),
            _ => None,
        }
    };
    let mut changes: Vec<(usize, Value)> = Vec::new();
    for (index, column) in entity.columns.iter().enumerate() {
        if column.virtual_column {
            continue;
        }
        let value = js::get(target, &column.property)?;
        if matches!(value, Value::Undefined) {
            continue;
        }
        if let Some(row) = &loaded
            && !changed(column, &value, &js::get(row, &column.property)?)?
        {
            continue;
        }
        changes.push((index, value));
    }
    let insert = loaded.is_none();
    if !insert && changes.is_empty() {
        return Ok(target.clone());
    }
    runner.query("START TRANSACTION".into(), Vec::new()).await?;
    let written = async {
        if insert {
            let (text, params) = insert_statement(entity, |column| {
                let index = entity.columns.iter().position(|c| std::ptr::eq(c, column));
                Ok(changes
                    .iter()
                    .find(|(i, _)| Some(*i) == index)
                    .map_or(Value::Undefined, |(_, v)| v.clone()))
            })?;
            let results = runner.query(text, params).await?;
            generated_map(entity, &results, true)
        } else {
            let mut sets = Vec::new();
            let mut params = Vec::new();
            for (index, value) in &changes {
                let column = &entity.columns[*index];
                params.push(persistent(value.clone(), column)?);
                sets.push(format!("{} = ${}", escape(&column.database)?, params.len()));
            }
            let mut returning = Vec::new();
            for (index, column) in entity.columns.iter().enumerate() {
                if column.update_date {
                    if !changes.iter().any(|(i, _)| *i == index) {
                        sets.push(format!("{} = CURRENT_TIMESTAMP", escape(&column.database)?));
                    }
                    returning.push(escape(&column.database)?);
                }
            }
            params.push(id.clone());
            let mut text = format!(
                "UPDATE {} SET {} WHERE {}",
                escape(&entity.table)?,
                sets.join(", "),
                one_id(
                    &escape(&primary.database)?,
                    &format!("${}", params.len()),
                    legacy
                )
            );
            if !returning.is_empty() {
                text.push_str(&format!(" RETURNING {}", returning.join(", ")));
            }
            let results = runner.query(text, params).await?;
            generated_map(entity, &results, true)
        }
    }
    .await;
    let generated = match written {
        Ok(map) => map,
        Err(thrown) => {
            let _ = runner.query("ROLLBACK".into(), Vec::new()).await;
            return Err(thrown);
        }
    };
    if let Err(thrown) = runner.query("COMMIT".into(), Vec::new()).await {
        let _ = runner.query("ROLLBACK".into(), Vec::new()).await;
        return Err(thrown);
    }
    // `updateSpecialColumnsInInsertedAndUpdatedEntities()`
    for column in entity.columns.iter().filter(|c| !c.virtual_column) {
        if column.nullable && matches!(js::get(target, &column.property)?, Value::Undefined) {
            js::set(target, &column.property, Value::Null)?;
        }
    }
    merge_generated(entity, target, &generated)?;
    Ok(target.clone())
}

/// `repository.insert(values)`: one INSERT, its returned values merged into `values`.
pub(super) fn insert(pool: &Arc<Pool>, entity: &Arc<Entity>, values: Value) -> Value {
    let checked = (|| -> Result<(), Thrown> {
        match &values {
            Value::Object(_) => {}
            Value::Array(_) => return Err(refuse("`insert()` of an array (not supported yet)")),
            _ => return Err(refuse("`insert()` of a value that is no object")),
        }
        if let Some(relation) = relation_with_value(entity, &values)? {
            return Err(refuse_relation("insert", &relation));
        }
        Ok(())
    })();
    if let Err(thrown) = checked {
        return rejected(thrown);
    }
    let pool = Arc::clone(pool);
    let entity = Arc::clone(entity);
    js::async_fn(async move {
        js::await_value(Value::Undefined).await?;
        let (text, params) =
            insert_statement(&entity, |column| js::get(&values, &column.property))?;
        let runner = Runner::new(&pool);
        let results = runner.query(text, params).await;
        runner.release();
        let results = results?;
        let raw = match results.as_slice() {
            [result] => rows(result)?,
            _ => Value::array(Vec::new()),
        };
        let map = generated_map(&entity, &results, false)?;
        merge_generated(&entity, &values, &map)?;
        // `metadata.getEntityIdMap(valueSet)` (null and undefined skipped).
        let mut ids = Object::new();
        for index in entity.primary() {
            let column = &entity.columns[index];
            let value = js::get(&values, &column.property)?;
            if !value.is_nullish() {
                ids.set(JsString::from(column.property.as_str()), value);
            }
        }
        let identifier = if ids.is_empty() {
            Value::Undefined
        } else {
            Value::from_object(ids)
        };
        let mut result = Object::instance_of("InsertResult");
        result.set(
            JsString::from("identifiers"),
            Value::array(vec![identifier]),
        );
        result.set(
            JsString::from("generatedMaps"),
            Value::array(vec![map_object(&entity, &map)]),
        );
        result.set(JsString::from("raw"), raw);
        Ok(Value::from_object(result))
    })
}

/// The WHERE condition of `update()`/`delete()` criteria (no alias): ids
/// (`whereInIds`) or an object of columns (`where`).
fn criteria(
    entity: &Entity,
    legacy: bool,
    criteria: &Value,
    method: &str,
) -> Result<(String, Vec<Value>), Thrown> {
    let empty = || {
        find::typeorm_error(
            "TypeORMError",
            &format!("Empty criteria(s) are not allowed for the {method} method."),
        )
    };
    let single = |v: &Value| matches!(v, Value::String(_) | Value::Number(_));
    let ids = match criteria {
        Value::Undefined | Value::Null => return Err(empty()),
        Value::String(s) if s.is_empty() => return Err(empty()),
        Value::Array(items) => {
            let items = items.borrow().clone();
            if items.is_empty() {
                return Err(empty());
            }
            if !items.iter().all(single) {
                return Err(refuse(format!(
                    "`{method}()` criteria that are an array of objects (not supported yet)"
                )));
            }
            Some(items)
        }
        value if single(value) => Some(vec![value.clone()]),
        Value::Object(_) => None,
        _ => {
            return Err(refuse(format!(
                "`{method}()` criteria of this type (not supported yet)"
            )));
        }
    };
    let mut where_ = Where {
        entity,
        legacy,
        params: Vec::new(),
    };
    if let Some(ids) = ids {
        let primary = single_primary(entity, method)?;
        let path = escape(&primary.database)?;
        let condition = if ids.len() == 1 {
            let parameter = where_.parameter(ids[0].clone());
            one_id(&path, &parameter, legacy)
        } else {
            let list: Vec<String> = ids.into_iter().map(|v| where_.parameter(v)).collect();
            format!("{path} IN ({})", list.join(", "))
        };
        return Ok((condition, where_.params));
    }
    let entries = objects::own_entries(criteria)?;
    if entries.is_empty() {
        return Err(empty());
    }
    let mut parts = Vec::new();
    for (key, value) in entries {
        let key = key.to_string_lossy();
        let Some(index) = entity.column(&key) else {
            return Err(refuse(format!(
                "`{method}()` criteria on `{key}`, which is no column of `{}` (not supported yet)",
                entity.name
            )));
        };
        if value.is_nullish() {
            return Err(refuse(format!(
                "`{method}()` criteria with a null or undefined value (TypeORM 1.x and 0.3.x treat them differently)"
            )));
        }
        let path = escape(&entity.columns[index].database)?;
        let value = match entity::operator_of(&value) {
            Some(op) if op.kind == "equal" => op.final_value(),
            _ => value,
        };
        parts.push(where_.predicate(&path, &value)?);
    }
    let condition = if parts.len() == 1 {
        parts.remove(0)
    } else {
        format!("({})", parts.join(" AND "))
    };
    Ok((condition, where_.params))
}

/// `repository.update(criteria, partial)`.
pub(super) fn update(
    pool: &Arc<Pool>,
    entity: &Arc<Entity>,
    legacy: bool,
    target: Value,
    partial: Value,
) -> Value {
    let built = (|| -> Result<(String, Vec<Value>), Thrown> {
        if !matches!(partial, Value::Object(_)) {
            return Err(refuse("`update()` with values that are no object"));
        }
        let mut sets = Vec::new();
        let mut params = Vec::new();
        let mut updated = Vec::new();
        for (key, value) in objects::own_entries(&partial)? {
            if matches!(value, Value::Undefined) {
                continue;
            }
            let key = key.to_string_lossy();
            let Some(index) = entity.column(&key) else {
                if entity.relation(&key).is_some() {
                    return Err(refuse_relation("update", &key));
                }
                return Err(find::property_not_found(&key, entity));
            };
            if updated.contains(&index) {
                continue;
            }
            updated.push(index);
            let column = &entity.columns[index];
            params.push(persistent(value, column)?);
            sets.push(format!("{} = ${}", escape(&column.database)?, params.len()));
        }
        for (index, column) in entity.columns.iter().enumerate() {
            if column.update_date && !updated.contains(&index) {
                sets.push(format!("{} = CURRENT_TIMESTAMP", escape(&column.database)?));
            }
        }
        if sets.is_empty() {
            return Err(refuse(
                "`update()` without values (TypeORM throws `UpdateValuesMissingError`)",
            ));
        }
        let (condition, where_params) = criteria(entity, legacy, &target, "update")?;
        let offset = params.len();
        let condition = renumber(&condition, offset);
        params.extend(where_params);
        Ok((
            format!(
                "UPDATE {} SET {} WHERE {condition}",
                escape(&entity.table)?,
                sets.join(", ")
            ),
            params,
        ))
    })();
    run_result(pool, built, |raw, affected| {
        let mut result = Object::instance_of("UpdateResult");
        result.set(JsString::from("generatedMaps"), Value::array(Vec::new()));
        result.set(JsString::from("raw"), raw);
        result.set(JsString::from("affected"), affected);
        Value::from_object(result)
    })
}

/// `repository.delete(criteria)`.
pub(super) fn delete(pool: &Arc<Pool>, entity: &Arc<Entity>, legacy: bool, target: Value) -> Value {
    let built = criteria(entity, legacy, &target, "delete").and_then(|(condition, params)| {
        Ok((
            format!("DELETE FROM {} WHERE {condition}", escape(&entity.table)?),
            params,
        ))
    });
    run_result(pool, built, |raw, affected| {
        let mut result = Object::instance_of("DeleteResult");
        result.set(JsString::from("raw"), raw);
        result.set(JsString::from("affected"), affected);
        Value::from_object(result)
    })
}

/// Shifts the `$n` placeholders of a condition built from 1 by `offset`.
fn renumber(condition: &str, offset: usize) -> String {
    if offset == 0 {
        return condition.to_owned();
    }
    let mut out = String::new();
    let mut chars = condition.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '$' && chars.peek().is_some_and(char::is_ascii_digit) {
            let mut digits = String::new();
            while let Some(d) = chars.peek().copied().filter(char::is_ascii_digit) {
                digits.push(d);
                chars.next();
            }
            let n: usize = digits.parse().unwrap_or(0);
            out.push_str(&format!("${}", n + offset));
        } else {
            out.push(c);
        }
    }
    out
}

/// Runs a query builder's statement outside a transaction: `raw` (node-pg's rows) and
/// `affected` (its row count) make the result.
pub(super) fn run_result(
    pool: &Arc<Pool>,
    built: Result<(String, Vec<Value>), Thrown>,
    make: impl FnOnce(Value, Value) -> Value + Send + 'static,
) -> Value {
    let (text, params) = match built {
        Ok(built) => built,
        Err(thrown) => return rejected(thrown),
    };
    let pool = Arc::clone(pool);
    js::async_fn(async move {
        js::await_value(Value::Undefined).await?;
        let runner = Runner::new(&pool);
        let results = runner.query(text, params).await;
        runner.release();
        let results = results?;
        let [result] = results.as_slice() else {
            return Err(refuse("a write statement with several results"));
        };
        Ok(make(
            rows(result)?,
            result.row_count.map_or(Value::Undefined, Value::Number),
        ))
    })
}
