//! TypeORM's query builders (1.1.3, and 0.3.31 where noted) on the postgres driver:
//! `repository.createQueryBuilder(alias?)` and the `SelectQueryBuilder`,
//! `InsertQueryBuilder`, `UpdateQueryBuilder` and `DeleteQueryBuilder` it leads to
//! (M13 T4).
//!
//! A builder is an object the application holds ([`Object::injected`] of a [`Builder`]);
//! the frontend turns every method call on a value of one of these types into the
//! package call `typeorm.qb(builder, method, ...args)` ([`call`]). Like TypeORM's,
//! a builder keeps an expression map that its methods change and that its terminal
//! methods turn into SQL:
//!
//! - **SQL text** is written as TypeORM writes it: `createSelectExpression()` (with the
//!   columns `buildEscapedEntityColumnSelects()` gives each alias),
//!   `createJoinExpression()`, `createWhereExpression()`, `createOrderByExpression()`,
//!   `createLimitOffsetExpression()`, then `replacePropertyNamesForTheWholeQuery()`
//!   (`alias.property` -> `"alias"."column"`, a port of its regular expression,
//!   [`replace_property_names`]) and the driver's `escapeQueryWithParameters()`
//!   (`:name` -> `$n` in the order they appear, `:...list` -> one parameter per
//!   element, [`escape_parameters`]).
//! - **Where conditions** are strings (objects, `Brackets` and functions are refused).
//! - **Joins** are `innerJoin`/`leftJoin('alias.relation', 'joined', condition?,
//!   parameters?)` of the main alias's many-to-one, one-to-many and one-to-one
//!   relations (a join from a joined alias is refused: 1.x nests such joins, 0.3.x
//!   does not). Their columns may be selected for `getRawMany()`/`getRawOne()`;
//!   entities with joined relations (`...AndSelect`, a selected join) are not built.
//! - **`skip`/`take` with joins** run TypeORM's two queries: `SELECT DISTINCT` of the
//!   primary keys over the query as a subquery (`"distinctAlias"`), then the query with
//!   `alias.pk IN (...)` (numbers inlined, other ids as parameters).
//! - **Results**: `getRawMany()` is node-pg's rows, `getMany()`/`getOne()` the entities
//!   of [`entity::hydrate_as`], `getCount()` and `getManyAndCount()`'s count
//!   (`COUNT(1)`, `COUNT(DISTINCT(...))` with joins; `lazyCount()` skips the query when
//!   the page tells the total).
//! - **Writes**: `insert().values(object | array).orIgnore?().execute()` (`INSERT INTO
//!   "t" AS "Alias"(...) VALUES (...), (...) [ON CONFLICT DO NOTHING] RETURNING ...`,
//!   generated values merged into the value objects by row index), `update(Entity?,
//!   values?).set(values).where(...).execute()` and `delete().where(...).execute()`
//!   (no alias prefixes: `"column"`).
//!
//! Versions: 0.3.31 lists explicitly selected columns in metadata order (1.x in the
//! order they were selected) and writes an `ORDER BY` of a selection's alias unquoted
//! (1.x quotes it); both follow the installed version.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, PoisonError},
};

use crate::{
    Outcome,
    di::{self, Injected},
    exception::Thrown,
    js::{self, JsString, Object, Value, number, objects},
    pg::{self, Pool, Results},
};

use super::{
    entity::{self, Column, Entity},
    find::{alias_of, escape, property_not_found, typeorm_error},
    persist::{self, Runner},
    rows,
};

fn refuse(what: impl Into<String>) -> Thrown {
    Thrown::unsupported(what.into())
}

fn rejected(thrown: Thrown) -> Value {
    js::async_fn(async move { Err(thrown) })
}

fn error(message: &str) -> Thrown {
    typeorm_error("TypeORMError", message)
}

/// Which builder: `SelectQueryBuilder`, `InsertQueryBuilder`, ...
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Select,
    Insert,
    Update,
    Delete,
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Kind::Select => "select",
            Kind::Insert => "insert",
            Kind::Update => "update",
            Kind::Delete => "delete",
        }
    }
}

/// An alias of the expression map (every one has entity metadata here).
#[derive(Clone)]
struct Alias {
    name: Option<String>,
    entity: Arc<Entity>,
}

#[derive(Clone)]
struct Selection {
    selection: String,
    alias: Option<String>,
}

/// A join of a relation of the main alias.
#[derive(Clone)]
struct Join {
    direction: &'static str,
    parent: String,
    relation: String,
    alias: String,
    condition: Option<String>,
    entity: Arc<Entity>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Clause {
    Simple,
    And,
    Or,
}

#[derive(Clone)]
struct Order {
    order: String,
    nulls: Option<String>,
}

impl Order {
    fn text(&self) -> String {
        match &self.nulls {
            Some(nulls) => format!("{} {nulls}", self.order),
            None => self.order.clone(),
        }
    }
}

/// The expression map.
#[derive(Clone)]
struct State {
    kind: Kind,
    pool: Arc<Pool>,
    entities: Arc<Vec<Arc<Entity>>>,
    legacy: bool,
    aliases: Vec<Alias>,
    main: usize,
    selects: Vec<Selection>,
    joins: Vec<Join>,
    wheres: Vec<(Clause, String)>,
    params: Vec<(String, Value)>,
    orders: Vec<(String, Order)>,
    skip: Option<f64>,
    take: Option<f64>,
    limit: Option<f64>,
    offset: Option<f64>,
    /// `values()` of an insert, `set()` (or `update(values)`) of an update.
    values: Option<Value>,
    on_ignore: bool,
    query_entity: bool,
    parameter_index: usize,
    extra_where: Option<String>,
    /// `insert()`/`update()`/`delete()` made another builder of this one, whose
    /// expression map TypeORM changed on the way.
    converted: bool,
}

/// A query builder the application holds.
pub struct Builder(Mutex<State>);

fn value_of(state: State) -> Value {
    Value::from_object(Object::injected(Injected::Object {
        instance: Arc::new(Builder(Mutex::new(state))),
        dispatch: None,
    }))
}

fn builder_of(value: &Value) -> Option<Arc<Builder>> {
    let Value::Object(object) = value else {
        return None;
    };
    let object = object.borrow();
    match object.injected_instance()? {
        Injected::Object { instance, .. } => Arc::clone(instance).downcast::<Builder>().ok(),
        Injected::Value(_) => None,
    }
}

/// `repository.createQueryBuilder(alias?, queryRunner?)`: `select(alias).from(Entity,
/// alias)`, the alias defaulting to the class name.
pub(super) fn start(
    pool: &Arc<Pool>,
    entity: &Arc<Entity>,
    entities: &Arc<Vec<Arc<Entity>>>,
    legacy: bool,
    alias: Value,
    runner: Value,
) -> Outcome {
    if !matches!(runner, Value::Undefined) {
        return Err(refuse(
            "`createQueryBuilder(alias, queryRunner)` with a query runner",
        ));
    }
    let alias = match alias {
        Value::Undefined | Value::Null => entity.name.clone(),
        Value::String(s) if !s.is_empty() => s.to_string_lossy(),
        _ => {
            return Err(refuse(
                "a query builder alias that is no name (an empty or non-string alias)",
            ));
        }
    };
    if alias.len() > 63 {
        return Err(refuse(format!(
            "the alias `{alias}`, longer than postgres's 63 characters (TypeORM shortens it with a hash)"
        )));
    }
    Ok(value_of(State {
        kind: Kind::Select,
        pool: Arc::clone(pool),
        entities: Arc::clone(entities),
        legacy,
        aliases: vec![Alias {
            name: Some(alias.clone()),
            entity: Arc::clone(entity),
        }],
        main: 0,
        selects: vec![Selection {
            selection: alias,
            alias: None,
        }],
        joins: Vec::new(),
        wheres: Vec::new(),
        params: Vec::new(),
        orders: Vec::new(),
        skip: None,
        take: None,
        limit: None,
        offset: None,
        values: None,
        on_ignore: false,
        query_entity: false,
        parameter_index: 0,
        extra_where: None,
        converted: false,
    }))
}

/// `typeorm.qb(builder, method, ...args)`: a method of a query builder.
pub fn call(args: Vec<Value>) -> Outcome {
    let mut args = args.into_iter();
    let this = args.next().unwrap_or(Value::Undefined);
    let method = match args.next() {
        Some(Value::String(s)) => s.to_string_lossy(),
        _ => return Err(refuse("a query builder call without its method")),
    };
    let rest: Vec<Value> = args.collect();
    let Some(builder) = builder_of(&this) else {
        return di::call_value(&this, &method, &method, rest);
    };
    let arg = |i: usize| rest.get(i).cloned().unwrap_or(Value::Undefined);
    let mut state = builder.0.lock().unwrap_or_else(PoisonError::into_inner);
    if state.converted {
        return Err(refuse(format!(
            "`{method}()` of a query builder after `insert()`, `update()` or `delete()` made another builder of it (TypeORM changed its expression map on the way)"
        )));
    }
    let kind = state.kind;
    match (kind, method.as_str()) {
        (Kind::Select, "select") => select(&mut state, &arg(0), &arg(1), false)?,
        (Kind::Select, "addSelect") => select(&mut state, &arg(0), &arg(1), true)?,
        (Kind::Select | Kind::Update | Kind::Delete, "where") => {
            where_(&mut state, Clause::Simple, &arg(0), &arg(1))?;
        }
        (Kind::Select | Kind::Update | Kind::Delete, "andWhere") => {
            where_(&mut state, Clause::And, &arg(0), &arg(1))?;
        }
        (Kind::Select | Kind::Update | Kind::Delete, "orWhere") => {
            where_(&mut state, Clause::Or, &arg(0), &arg(1))?;
        }
        (Kind::Select | Kind::Update | Kind::Delete, "setParameter") => match arg(0) {
            Value::String(key) => set_parameter(&mut state, &key.to_string_lossy(), arg(1))?,
            _ => return Err(refuse("`setParameter()` with a key that is no string")),
        },
        (Kind::Select | Kind::Update | Kind::Delete, "setParameters") => {
            set_parameters(&mut state, &arg(0))?;
        }
        (Kind::Select, "innerJoin") => join(&mut state, "INNER", &rest)?,
        (Kind::Select, "leftJoin") => join(&mut state, "LEFT", &rest)?,
        (Kind::Select, "orderBy") => order_by(&mut state, &arg(0), &arg(1), &arg(2), true)?,
        (Kind::Select, "addOrderBy") => order_by(&mut state, &arg(0), &arg(1), &arg(2), false)?,
        (Kind::Select, "skip") => state.skip = numeric("skip", &arg(0))?,
        (Kind::Select, "take") => state.take = numeric("take", &arg(0))?,
        (Kind::Select, "limit") => state.limit = numeric("limit", &arg(0))?,
        (Kind::Select, "offset") => state.offset = numeric("offset", &arg(0))?,
        (
            Kind::Select,
            "getMany" | "getOne" | "getManyAndCount" | "getCount" | "getRawMany" | "getRawOne",
        ) => return Ok(execute_select(state.clone(), method)),
        (Kind::Select, "insert" | "delete") => {
            let mut other = state.clone();
            other.kind = if method == "insert" {
                Kind::Insert
            } else {
                Kind::Delete
            };
            state.converted = true;
            return Ok(value_of(other));
        }
        (Kind::Select, "update") => {
            let other = update(&state, arg(0), &arg(1))?;
            state.converted = true;
            return Ok(value_of(other));
        }
        (Kind::Insert, "values") => state.values = Some(arg(0)),
        // `orIgnore(statement = true)`
        (Kind::Insert, "orIgnore") => {
            state.on_ignore = matches!(arg(0), Value::Undefined) || arg(0).truthy();
        }
        (Kind::Update, "set") => state.values = Some(arg(0)),
        (Kind::Insert | Kind::Update | Kind::Delete, "execute") => {
            return Ok(execute_write(state.clone()));
        }
        _ => {
            return Err(refuse(format!(
                "`{method}()` of a TypeORM {} query builder",
                kind.name()
            )));
        }
    }
    drop(state);
    Ok(this)
}

/// The text of a value in a TypeORM error message (`${value}`).
fn display(value: &Value) -> Result<String, Thrown> {
    Ok(match value {
        Value::Undefined => "undefined".to_owned(),
        Value::Null => "null".to_owned(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => number::to_string(*n),
        Value::String(s) => s.to_string_lossy(),
        _ => return Err(refuse("an order value that is an object or array")),
    })
}

/// A string option of a call, or a refusal naming it.
fn text(value: &Value, what: &str) -> Result<String, Thrown> {
    match value {
        Value::String(s) => Ok(s.to_string_lossy()),
        _ => Err(refuse(format!("{what} that is no string"))),
    }
}

/// `select(selection, alias?)` / `addSelect(selection, alias?)`.
fn select(state: &mut State, selection: &Value, alias: &Value, add: bool) -> Result<(), Thrown> {
    let alias = match alias {
        Value::Undefined => None,
        Value::String(s) if !s.is_empty() => Some(s.to_string_lossy()),
        _ => return Err(refuse("a selection alias that is empty or no string")),
    };
    let list = match selection {
        Value::Array(items) => {
            let items = items.borrow().clone();
            let mut list = Vec::new();
            for item in &items {
                list.push(Selection {
                    selection: text(item, "a selection")?,
                    alias: None,
                });
            }
            Some(list)
        }
        value if !value.truthy() => None,
        Value::String(s) => Some(vec![Selection {
            selection: s.to_string_lossy(),
            alias,
        }]),
        _ => {
            return Err(refuse(
                "a selection that is no string or array of strings (a subquery)",
            ));
        }
    };
    match (list, add) {
        (Some(list), true) => state.selects.extend(list),
        (Some(list), false) => state.selects = list,
        (None, _) => {}
    }
    Ok(())
}

/// `setParameter(key, value)`.
fn set_parameter(state: &mut State, key: &str, value: Value) -> Result<(), Thrown> {
    if key.is_empty()
        || !key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.')
    {
        return Err(error(
            "QueryBuilder parameter keys may only contain numbers, letters, underscores, or periods.",
        ));
    }
    match state.params.iter_mut().find(|(k, _)| k == key) {
        Some((_, slot)) => *slot = value,
        None => state.params.push((key.to_owned(), value)),
    }
    Ok(())
}

/// `setParameters(object)`: `Object.entries()` in order.
fn set_parameters(state: &mut State, parameters: &Value) -> Result<(), Thrown> {
    if !matches!(parameters, Value::Object(_)) {
        return Err(refuse("query parameters that are no object"));
    }
    for (key, value) in objects::own_entries(parameters)? {
        set_parameter(state, &key.to_string_lossy(), value)?;
    }
    Ok(())
}

/// `where()`, `andWhere()`, `orWhere()` with a condition string.
fn where_(
    state: &mut State,
    clause: Clause,
    condition: &Value,
    parameters: &Value,
) -> Result<(), Thrown> {
    let Value::String(condition) = condition else {
        return Err(refuse(
            "a where condition that is no string (an object, `Brackets` or a function)",
        ));
    };
    let condition = condition.to_string_lossy();
    if clause == Clause::Simple {
        state.wheres.clear();
        if !condition.is_empty() {
            state.wheres.push((Clause::Simple, condition));
        }
    } else {
        state.wheres.push((clause, condition));
    }
    if parameters.truthy() {
        set_parameters(state, parameters)?;
    }
    Ok(())
}

/// The single primary column of an entity.
fn single_primary(entity: &Entity) -> Result<&Column, Thrown> {
    let mut primary = entity.primary();
    match (primary.next(), primary.next()) {
        (Some(i), None) => Ok(&entity.columns[i]),
        _ => Err(refuse(format!(
            "a join of `{}`, whose primary key has several columns",
            entity.name
        ))),
    }
}

fn entity_named<'a>(state: &'a State, name: &str) -> Result<&'a Arc<Entity>, Thrown> {
    state
        .entities
        .iter()
        .find(|e| e.name == name)
        .ok_or_else(|| {
            refuse(format!(
                "the entity `{name}`, which the data source does not list"
            ))
        })
}

/// `innerJoin(property, alias, condition?, parameters?)` / `leftJoin(...)`.
fn join(state: &mut State, direction: &'static str, args: &[Value]) -> Result<(), Thrown> {
    let arg = |i: usize| args.get(i).cloned().unwrap_or(Value::Undefined);
    if arg(3).truthy() {
        set_parameters(state, &arg(3))?;
    }
    let target = text(
        &arg(0),
        "a join target (an entity class, a table or a subquery)",
    )?;
    let (Some((parent, path)), alias) = (target.split_once('.'), arg(1)) else {
        return Err(refuse(
            "a join of something else than `alias.relation` (an entity class, a table or a subquery)",
        ));
    };
    if parent.is_empty() || path.is_empty() || path.contains('.') {
        return Err(refuse(format!(
            "the join target `{target}` (only `alias.relation` is supported)"
        )));
    }
    let main = &state.aliases[state.main];
    if main.name.as_deref() != Some(parent) {
        if state
            .aliases
            .iter()
            .any(|a| a.name.as_deref() == Some(parent))
        {
            return Err(refuse(format!(
                "a join from the joined alias `{parent}` (TypeORM 1.x nests such joins, 0.3.x does not)"
            )));
        }
        return Err(error(&format!(
            "\"{parent}\" alias was not found. Maybe you forgot to join it?"
        )));
    }
    let Some(relation) = main.entity.relation(path).cloned() else {
        return Err(error(&format!(
            "Relation with property path {path} in entity was not found."
        )));
    };
    let alias = match alias {
        Value::String(s) if !s.is_empty() => s.to_string_lossy(),
        _ => return Err(refuse("a join alias that is empty or no string")),
    };
    let condition = match arg(2) {
        Value::Undefined | Value::Null => None,
        Value::String(s) => Some(s.to_string_lossy()),
        _ => return Err(refuse("a join condition that is no string")),
    };
    let target_entity = Arc::clone(entity_named(state, &relation.target)?);
    if relation.join_column.is_none() {
        let inverse = relation
            .inverse
            .as_deref()
            .and_then(|name| target_entity.relation(name));
        if inverse.is_none_or(|r| r.join_column.is_none()) {
            return Err(refuse(format!(
                "a join of the relation `{path}`, whose inverse side the build did not read"
            )));
        }
    }
    state.joins.push(Join {
        direction,
        parent: parent.to_owned(),
        relation: path.to_owned(),
        alias: alias.clone(),
        condition,
        entity: Arc::clone(&target_entity),
    });
    state.aliases.push(Alias {
        name: Some(alias),
        entity: target_entity,
    });
    Ok(())
}

/// Whether a key is a canonical array index, which JavaScript objects order first.
fn index_like(key: &str) -> bool {
    key == "0"
        || (!key.is_empty()
            && !key.starts_with('0')
            && key.bytes().all(|b| b.is_ascii_digit())
            && key.len() < 10)
}

/// `validateOrderByCondition()` of one entry.
fn validated(key: &str, order: &Value, nulls: Option<&Value>) -> Result<Order, Thrown> {
    let direction = |value: &Value| -> Result<String, Thrown> {
        match value {
            Value::String(s) if matches!(s.to_string_lossy().as_str(), "ASC" | "DESC") => {
                Ok(s.to_string_lossy())
            }
            other => Err(error(&format!(
                "Invalid order direction \"{}\" for \"{key}\". Allowed values: ASC, DESC.",
                display(other)?
            ))),
        }
    };
    match nulls {
        None => match order {
            Value::String(_) => Ok(Order {
                order: direction(order)?,
                nulls: None,
            }),
            _ => Err(error(&format!(
                "Invalid order-by value for \"{key}\". Expected \"ASC\", \"DESC\", or {{ order, nulls }} object."
            ))),
        },
        Some(nulls) => {
            let order = direction(order)?;
            match nulls {
                Value::Undefined => Ok(Order { order, nulls: None }),
                Value::String(s)
                    if matches!(s.to_string_lossy().as_str(), "NULLS FIRST" | "NULLS LAST") =>
                {
                    Ok(Order {
                        order,
                        nulls: Some(s.to_string_lossy()),
                    })
                }
                other => Err(error(&format!(
                    "Invalid nulls option \"{}\" for \"{key}\". Allowed values: NULLS FIRST, NULLS LAST.",
                    display(other)?
                ))),
            }
        }
    }
}

/// `orderBy(sort, order = "ASC", nulls?)` (`replace`) / `addOrderBy(...)`.
fn order_by(
    state: &mut State,
    sort: &Value,
    order: &Value,
    nulls: &Value,
    replace: bool,
) -> Result<(), Thrown> {
    if replace && !sort.truthy() {
        state.orders.clear();
        return Ok(());
    }
    let entries: Vec<(String, Order)> = match sort {
        Value::String(key) => {
            let key = key.to_string_lossy();
            let order = match order {
                Value::Undefined => Value::str("ASC"),
                other => other.clone(),
            };
            let entry = if nulls.truthy() {
                validated(&key, &order, Some(nulls))?
            } else {
                validated(&key, &order, None)?
            };
            vec![(key, entry)]
        }
        Value::Object(_) if replace => {
            let mut list = Vec::new();
            for (key, value) in objects::own_entries(sort)? {
                let key = key.to_string_lossy();
                let entry = match &value {
                    Value::Object(_) => validated(
                        &key,
                        &js::get(&value, "order")?,
                        Some(&js::get(&value, "nulls")?),
                    )?,
                    other => validated(&key, other, None)?,
                };
                list.push((key, entry));
            }
            list
        }
        _ => return Err(refuse("an order criterion that is no string")),
    };
    if entries.iter().any(|(key, _)| index_like(key)) {
        return Err(refuse(
            "an order criterion that is an array index (JavaScript orders such keys first)",
        ));
    }
    if replace {
        state.orders = entries;
    } else {
        for (key, entry) in entries {
            match state.orders.iter_mut().find(|(k, _)| *k == key) {
                Some((_, slot)) => *slot = entry,
                None => state.orders.push((key, entry)),
            }
        }
    }
    Ok(())
}

/// `validateNumericInput(label, value)` (`normalizeNumber`: `Number(value)`).
fn numeric(label: &str, value: &Value) -> Result<Option<f64>, Thrown> {
    let n = match value {
        Value::Undefined | Value::Null => return Ok(None),
        Value::Number(n) => *n,
        Value::String(s) => number::from_js_string(s),
        Value::Bool(b) => f64::from(u8::from(*b)),
        _ => return Err(refuse(format!("a `{label}()` value of this type"))),
    };
    if n.is_nan() {
        return Err(error(&format!(
            "Provided \"{label}\" value is not a number. Please provide a numeric value."
        )));
    }
    Ok(Some(n))
}

/// `QueryBuilder.update(entityOrValues, values?)`: an `UpdateQueryBuilder` of a copy.
fn update(state: &State, first: Value, second: &Value) -> Result<State, Thrown> {
    let mut other = state.clone();
    other.kind = Kind::Update;
    let values = if matches!(second, Value::Undefined | Value::Null) {
        first.clone()
    } else {
        second.clone()
    };
    if let Some(name) = entity::class_of(&first) {
        let entity = Arc::clone(entity_named(state, &name)?);
        // `createFromAlias(Entity)`: an alias named after the table.
        other.aliases.push(Alias {
            name: Some(entity.table.clone()),
            entity,
        });
        other.main = other.aliases.len() - 1;
    } else if matches!(first, Value::String(_)) {
        return Err(refuse("`update(tableName)`"));
    }
    other.values = Some(values);
    Ok(other)
}

// -----------------------------------------------------------------------------------
// SQL
// -----------------------------------------------------------------------------------

/// JavaScript's `String.prototype.trim()`.
fn js_trim(text: &str) -> &str {
    let white = |c: char| u16::try_from(c as u32).is_ok_and(number::is_js_whitespace);
    text.trim_matches(white)
}

/// `findColumnWithPropertyPath(path)`: a column, else a relation's single join column.
fn column_with_property_path(entity: &Entity, path: &str) -> Option<usize> {
    if let Some(i) = entity.columns.iter().position(|c| c.property == path) {
        return Some(i);
    }
    let join = entity.relation(path)?.join_column.as_deref()?;
    entity.columns.iter().position(|c| c.database == join)
}

/// `buildEscapedEntityColumnSelects(alias, metadata)`: `(selection, alias)` pairs.
fn entity_selects(
    state: &State,
    alias: &str,
    entity: &Entity,
) -> Result<Vec<(String, Option<String>)>, Thrown> {
    let key = |i: usize| format!("{alias}.{}", entity.columns[i].property);
    let has_main = state.selects.iter().any(|s| s.selection == alias);
    let mut columns: Vec<usize> = if has_main {
        (0..entity.columns.len()).collect()
    } else {
        Vec::new()
    };
    if state.legacy {
        // 0.3.x: the selected columns in metadata order.
        for i in 0..entity.columns.len() {
            if state.selects.iter().any(|s| s.selection == key(i)) {
                columns.push(i);
            }
        }
    } else {
        // 1.x: in the order they were selected (`columnsMap`: the last column of a key).
        for s in &state.selects {
            if let Some(i) = (0..entity.columns.len())
                .rev()
                .find(|&i| key(i) == s.selection)
            {
                columns.push(i);
            }
        }
    }
    if columns.is_empty() {
        return Ok(Vec::new());
    }
    if state.query_entity {
        let missing: Vec<usize> = entity.primary().filter(|i| !columns.contains(i)).collect();
        columns.extend(missing);
    }
    let mut out = Vec::new();
    for &i in &columns {
        let column = &entity.columns[i];
        let path = format!("{}.{}", escape(alias)?, escape(&column.database)?);
        let matching: Vec<&Selection> = state
            .selects
            .iter()
            .filter(|s| s.selection == key(i))
            .collect();
        if matching.is_empty() {
            out.push((path.clone(), Some(alias_of(alias, &column.database)?)));
        }
        for s in matching {
            let name = match &s.alias {
                Some(name) => name.clone(),
                None => alias_of(alias, &column.database)?,
            };
            out.push((path.clone(), Some(name)));
        }
    }
    Ok(out)
}

/// `findEntityColumnSelects(alias, metadata)`: the selections an alias's columns cover.
fn covered(state: &State, alias: &str, entity: &Entity) -> Vec<usize> {
    (0..state.selects.len())
        .filter(|&i| {
            let s = &state.selects[i].selection;
            s == alias
                || entity
                    .columns
                    .iter()
                    .any(|c| *s == format!("{alias}.{}", c.property))
        })
        .collect()
}

fn main_alias(state: &State) -> (&str, &Arc<Entity>) {
    let main = &state.aliases[state.main];
    (main.name.as_deref().unwrap_or(""), &main.entity)
}

/// `createSelectExpression()`.
fn select_expression(state: &State) -> Result<String, Thrown> {
    let (name, entity) = main_alias(state);
    let mut all = entity_selects(state, name, entity)?;
    let mut excluded = covered(state, name, entity);
    for join in &state.joins {
        all.extend(entity_selects(state, &join.alias, &join.entity)?);
        excluded.extend(covered(state, &join.alias, &join.entity));
    }
    for (i, s) in state.selects.iter().enumerate() {
        if !excluded.contains(&i) {
            all.push((s.selection.clone(), s.alias.clone()));
        }
    }
    if all.is_empty() {
        all.push(("*".to_owned(), None));
    }
    let mut parts = Vec::new();
    for (selection, alias) in all {
        parts.push(match alias {
            Some(alias) => format!("{selection} AS {}", escape(&alias)?),
            None => selection,
        });
    }
    Ok(format!(
        "SELECT {} FROM {} {}",
        parts.join(", "),
        escape(&entity.table)?,
        escape(name)?
    ))
}

/// `createJoinExpression()` (joins of the main alias only).
fn join_expression(state: &State) -> Result<String, Thrown> {
    let (_, parent) = main_alias(state);
    let mut parts = Vec::new();
    for join in &state.joins {
        let Some(relation) = parent.relation(&join.relation) else {
            return Err(refuse("a join of a relation the entity does not have"));
        };
        let condition = if relation.join_column.is_some() {
            let referenced = single_primary(&join.entity)?;
            format!(
                "{}.{}={}.{}.{}",
                join.alias,
                referenced.property,
                join.parent,
                relation.property,
                referenced.property
            )
        } else {
            let inverse = relation
                .inverse
                .as_deref()
                .and_then(|name| join.entity.relation(name))
                .ok_or_else(|| refuse("a join without its inverse side"))?;
            let referenced = single_primary(parent)?;
            format!(
                "{}.{}.{}={}.{}",
                join.alias, inverse.property, referenced.property, join.parent, referenced.property
            )
        };
        let appended = match &join.condition {
            Some(c) if !c.is_empty() => format!(" AND ({c})"),
            _ => String::new(),
        };
        parts.push(format!(
            " {} JOIN {} {} ON {condition}{appended}",
            join.direction,
            escape(&join.entity.table)?,
            escape(&join.alias)?
        ));
    }
    Ok(parts.join(" "))
}

/// `createWhereExpression()`.
fn where_expression(state: &State) -> Result<String, Thrown> {
    let clauses = state
        .wheres
        .iter()
        .enumerate()
        .map(|(index, (clause, condition))| match clause {
            Clause::Simple => condition.clone(),
            Clause::And if index > 0 => format!("AND {condition}"),
            Clause::Or if index > 0 => format!("OR {condition}"),
            _ => condition.clone(),
        })
        .collect::<Vec<_>>()
        .join(" ");
    let clauses = js_trim(&clauses);
    if matches!(state.kind, Kind::Update | Kind::Delete)
        && !state.wheres.is_empty()
        && (clauses.is_empty() || clauses == "1=1")
    {
        return Err(error(&format!(
            "Empty criteria(s) are not allowed for the {} operation. Provide a WHERE condition, or build the query without one to intentionally affect all rows.",
            state.kind.name()
        )));
    }
    let mut conditions: Vec<&str> = Vec::new();
    if !clauses.is_empty() && clauses != "1=1" {
        conditions.push(clauses);
    }
    if let Some(extra) = &state.extra_where {
        conditions.push(extra);
    }
    Ok(match conditions.as_slice() {
        [] => String::new(),
        [one] => format!(" WHERE {one}"),
        many => format!(" WHERE ( {} )", many.join(" ) AND ( ")),
    })
}

/// `createOrderByExpression()`.
fn order_by_expression(state: &State) -> Result<String, Thrown> {
    if state.orders.is_empty() {
        return Ok(String::new());
    }
    let mut parts = Vec::new();
    for (key, order) in &state.orders {
        let value = order.text();
        if !state.legacy
            && state
                .selects
                .iter()
                .any(|s| s.alias.as_deref() == Some(key))
        {
            parts.push(format!("{} {value}", escape(key)?));
            continue;
        }
        let selected = state
            .selects
            .iter()
            .find(|s| s.selection == *key)
            .is_some_and(|s| s.alias.is_none());
        if selected && let Some((alias_name, path)) = key.split_once('.') {
            let alias = state
                .aliases
                .iter()
                .find(|a| a.name.as_deref() == Some(alias_name));
            if let Some(alias) = alias
                && let Some(i) = column_with_property_path(&alias.entity, path)
            {
                parts.push(format!(
                    "{} {value}",
                    escape(&alias_of(alias_name, &alias.entity.columns[i].database)?)?
                ));
                continue;
            }
        }
        parts.push(format!("{key} {value}"));
    }
    Ok(format!(" ORDER BY {}", parts.join(", ")))
}

fn limit_offset(limit: Option<f64>, offset: Option<f64>) -> String {
    match (limit, offset) {
        (Some(l), Some(o)) => format!(
            " LIMIT {} OFFSET {}",
            number::to_string(l),
            number::to_string(o)
        ),
        (Some(l), None) => format!(" LIMIT {}", number::to_string(l)),
        (None, Some(o)) => format!(" OFFSET {}", number::to_string(o)),
        (None, None) => String::new(),
    }
}

/// `SelectQueryBuilder.getQuery()`.
fn select_sql(state: &State) -> Result<String, Thrown> {
    let (mut limit, mut offset) = (state.limit, state.offset);
    if limit.is_none() && offset.is_none() && state.joins.is_empty() {
        limit = state.take;
        offset = state.skip;
    }
    let sql = format!(
        "{}{}{}{}{}",
        select_expression(state)?,
        join_expression(state)?,
        where_expression(state)?,
        order_by_expression(state)?,
        limit_offset(limit, offset)
    );
    replace_property_names(js_trim(&sql), state)
}

/// Names `Object.prototype` gives every object: `replacements[prefix][name]` would be
/// one of its functions.
const PROTOTYPE_NAMES: &[&str] = &[
    "constructor",
    "__defineGetter__",
    "__defineSetter__",
    "hasOwnProperty",
    "__lookupGetter__",
    "__lookupSetter__",
    "isPrototypeOf",
    "propertyIsEnumerable",
    "toString",
    "valueOf",
    "__proto__",
    "toLocaleString",
];

fn line_terminator(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}')
}

/// `replacePropertyNamesForTheWholeQuery(statement)`: every
/// `([ =(]|^)(<prefix>)([^ =(),]+)(?=[ =),]|$)` (multiline) whose property the alias's
/// entity names becomes `"alias"."column"` (`"column"` without alias prefixes:
/// update and delete builders).
fn replace_property_names(statement: &str, state: &State) -> Result<String, Thrown> {
    let prefixing = matches!(state.kind, Kind::Select | Kind::Insert);
    let mut table: Vec<(String, HashMap<String, String>)> = Vec::new();
    for alias in &state.aliases {
        let prefix = match &alias.name {
            Some(name) if prefixing && !name.is_empty() => format!("{name}."),
            _ => String::new(),
        };
        let at = match table.iter().position(|(p, _)| *p == prefix) {
            Some(at) => at,
            None => {
                table.push((prefix, HashMap::new()));
                table.len() - 1
            }
        };
        let entity = &alias.entity;
        let map = &mut table[at].1;
        for relation in &entity.relations {
            if let Some(join) = &relation.join_column {
                map.insert(relation.property.clone(), join.clone());
            }
        }
        for relation in &entity.relations {
            if let Some(join) = &relation.join_column {
                let target = entity_named(state, &relation.target)?;
                let referenced = single_primary(target)?;
                map.insert(
                    format!("{}.{}", relation.property, referenced.property),
                    join.clone(),
                );
            }
        }
        for column in &entity.columns {
            map.insert(column.database.clone(), column.database.clone());
        }
        for column in &entity.columns {
            map.insert(column.property.clone(), column.database.clone());
        }
    }
    if table.is_empty() {
        return Ok(statement.to_owned());
    }
    // `keys.map(escapeRegExp).join("|")` is empty when the only prefix is "".
    let grouped = table.iter().any(|(p, _)| !p.is_empty());
    let chars: Vec<char> = statement.chars().collect();
    let n = chars.len();
    let run = |c: char| !matches!(c, ' ' | '=' | '(' | ')' | ',');
    let ahead = |end: usize| {
        end == n || matches!(chars[end], ' ' | '=' | ')' | ',') || line_terminator(chars[end])
    };
    let mut out = String::with_capacity(statement.len());
    let mut pos = 0;
    while pos < n {
        let mut found = None;
        'alternatives: for pre in [1, 0] {
            if pre == 1 && !matches!(chars[pos], ' ' | '=' | '(') {
                continue;
            }
            if pre == 0 && !(pos == 0 || line_terminator(chars[pos - 1])) {
                continue;
            }
            let start = pos + pre;
            for (k, (prefix, _)) in table.iter().enumerate() {
                if !grouped && k > 0 {
                    break;
                }
                let prefix: Vec<char> = if grouped {
                    prefix.chars().collect()
                } else {
                    Vec::new()
                };
                if start + prefix.len() > n || chars[start..start + prefix.len()] != prefix[..] {
                    continue;
                }
                let from = start + prefix.len();
                let mut max = from;
                while max < n && run(chars[max]) {
                    max += 1;
                }
                let mut end = max;
                while end > from {
                    if ahead(end) {
                        found = Some((pre, k, from, end));
                        break 'alternatives;
                    }
                    end -= 1;
                }
            }
        }
        let Some((pre, k, from, end)) = found else {
            out.push(chars[pos]);
            pos += 1;
            continue;
        };
        let property: String = chars[from..end].iter().collect();
        let map = &table[k].1;
        if PROTOTYPE_NAMES.contains(&property.as_str()) && !map.contains_key(&property) {
            return Err(refuse(format!(
                "the property name `{property}` in a query (TypeORM would read `Object.prototype.{property}`)"
            )));
        }
        let pre: String = chars[pos..pos + pre].iter().collect();
        match map.get(&property).filter(|db| !db.is_empty()) {
            Some(database) if grouped => {
                let prefix = &table[k].0;
                let alias = &prefix[..prefix.len().saturating_sub(1)];
                out.push_str(&format!("{pre}{}.{}", escape(alias)?, escape(database)?));
            }
            Some(database) => out.push_str(&format!("{pre}{}", escape(database)?)),
            None => out.extend(&chars[pos..end]),
        }
        pos = end;
    }
    Ok(out)
}

/// The postgres driver's `escapeQueryWithParameters(sql, parameters)`:
/// `/:(\.\.\.)?([A-Za-z0-9_.]+)/g` -> `$n` (a name used again gets its first number;
/// `:...name` one number per element).
fn escape_parameters(
    sql: &str,
    params: &[(String, Value)],
) -> Result<(String, Vec<Value>), Thrown> {
    if params.is_empty() {
        return Ok((sql.to_owned(), Vec::new()));
    }
    let key_char = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '.';
    let chars: Vec<char> = sql.chars().collect();
    let n = chars.len();
    let mut out = String::with_capacity(sql.len());
    let mut values: Vec<Value> = Vec::new();
    let mut numbers: Vec<(String, usize)> = Vec::new();
    let mut pos = 0;
    while pos < n {
        if chars[pos] == ':' {
            let spread = pos + 4 < n
                && chars[pos + 1..pos + 4] == ['.', '.', '.']
                && key_char(chars[pos + 4]);
            let start = if spread { pos + 4 } else { pos + 1 };
            let mut end = start;
            while end < n && key_char(chars[end]) {
                end += 1;
            }
            if end > start {
                let key: String = chars[start..end].iter().collect();
                match params.iter().find(|(k, _)| *k == key) {
                    None => out.extend(&chars[pos..end]),
                    Some(_) if numbers.iter().any(|(k, _)| *k == key) => {
                        let number = numbers
                            .iter()
                            .find(|(k, _)| *k == key)
                            .map_or(0, |(_, n)| *n);
                        out.push_str(&format!("${number}"));
                    }
                    Some((_, value)) if spread => {
                        let Value::Array(items) = value else {
                            return Err(refuse(format!(
                                "the parameter `:...{key}`, whose value is no array"
                            )));
                        };
                        let items = items.borrow().clone();
                        let mut list = Vec::new();
                        for item in items {
                            values.push(item);
                            list.push(format!("${}", values.len()));
                        }
                        out.push_str(&list.join(", "));
                    }
                    Some((_, value)) => {
                        values.push(value.clone());
                        numbers.push((key, values.len()));
                        out.push_str(&format!("${}", values.len()));
                    }
                }
                pos = end;
                continue;
            }
        }
        out.push(chars[pos]);
        pos += 1;
    }
    Ok((out, values))
}

// -----------------------------------------------------------------------------------
// Execution
// -----------------------------------------------------------------------------------

/// `loadRawResults()`: the statement's single result.
async fn load(runner: &Runner, state: &State) -> Result<Results, Thrown> {
    let sql = select_sql(state)?;
    query(runner, &sql, &state.params).await
}

async fn query(runner: &Runner, sql: &str, params: &[(String, Value)]) -> Result<Results, Thrown> {
    let (text, values) = escape_parameters(sql, params)?;
    let mut results = runner.query(text, values).await?;
    if results.len() != 1 {
        return Err(refuse("a query builder statement with several results"));
    }
    Ok(results.remove(0))
}

/// A value of a row by its field name, through node-pg's parsers.
fn field(result: &Results, row: usize, name: &str) -> Result<Value, Thrown> {
    let Some(at) = result.fields.iter().position(|(n, _)| n == name) else {
        return Ok(Value::Undefined);
    };
    Ok(match &result.rows[row][at] {
        None => Value::Null,
        Some(bytes) => pg::types::parse(result.fields[at].1, bytes)?,
    })
}

fn execute_select(state: State, method: String) -> Value {
    js::async_fn(async move {
        js::await_value(Value::Undefined).await?;
        let runner = Runner::new(&state.pool);
        let outcome = select_steps(&runner, state, &method).await;
        runner.release();
        outcome
    })
}

async fn select_steps(runner: &Runner, mut state: State, method: &str) -> Outcome {
    match method {
        "getRawMany" | "getRawOne" => {
            state.query_entity = false;
            let result = load(runner, &state).await?;
            let rows = rows(&result)?;
            if method == "getRawMany" {
                return Ok(rows);
            }
            Ok(match &rows {
                Value::Array(items) => items.borrow().first().cloned().unwrap_or(Value::Undefined),
                _ => Value::Undefined,
            })
        }
        "getCount" => {
            state.query_entity = false;
            Ok(Value::Number(count(runner, &state).await?))
        }
        _ => {
            state.query_entity = true;
            for join in &state.joins {
                let selected = state.selects.iter().any(|s| {
                    s.selection == join.alias
                        || join
                            .entity
                            .columns
                            .iter()
                            .any(|c| s.selection == format!("{}.{}", join.alias, c.property))
                });
                if selected {
                    return Err(refuse(format!(
                        "`{method}()` with the joined alias `{}` selected (entities with joined relations are not built yet; `getRawMany()` reads them)",
                        join.alias
                    )));
                }
            }
            let entities = entities(runner, &state).await?;
            match method {
                "getMany" => Ok(Value::array(entities)),
                "getOne" => Ok(entities.into_iter().next().unwrap_or(Value::Null)),
                _ => {
                    let total = match lazy_count(&state, entities.len()) {
                        Some(total) => total,
                        None => {
                            state.query_entity = false;
                            count(runner, &state).await?
                        }
                    };
                    Ok(Value::array(vec![
                        Value::array(entities),
                        Value::Number(total),
                    ]))
                }
            }
        }
    }
}

/// The columns `RawSqlResultsToEntityTransformer` sets: every one when the alias itself
/// is selected, else those selected as `alias.property`.
fn selections(state: &State) -> Option<Vec<usize>> {
    let (name, entity) = main_alias(state);
    if state.selects.iter().any(|s| s.selection == name) {
        return None;
    }
    Some(
        (0..entity.columns.len())
            .filter(|&i| {
                state
                    .selects
                    .iter()
                    .any(|s| s.selection == format!("{name}.{}", entity.columns[i].property))
            })
            .collect(),
    )
}

/// `executeEntitiesAndRawResults()`: the main alias's entities.
async fn entities(runner: &Runner, state: &State) -> Result<Vec<Value>, Thrown> {
    let (name, entity) = main_alias(state);
    let truthy = |v: Option<f64>| v.is_some_and(|n| n != 0.0 && !n.is_nan());
    let result = if (truthy(state.skip) || truthy(state.take)) && !state.joins.is_empty() {
        paginate(runner, state).await?
    } else {
        Some(load(runner, state).await?)
    };
    let Some(result) = result else {
        return Ok(Vec::new());
    };
    if result.rows.is_empty() {
        return Ok(Vec::new());
    }
    entity::hydrate_as(entity, name, selections(state).as_deref(), &result)
}

/// `createOrderByCombinedWithSelectExpression(parent)`: the order's columns as
/// selections of the subquery, and the order on them.
fn combined(state: &State, parent: &str) -> Result<(String, Vec<(String, Order)>), Thrown> {
    let mut selects = Vec::new();
    let mut orders = Vec::new();
    for (key, order) in &state.orders {
        if let Some((alias_name, path)) = key.split_once('.') {
            let Some(alias) = state
                .aliases
                .iter()
                .find(|a| a.name.as_deref() == Some(alias_name))
            else {
                return Err(error(&format!(
                    "\"{alias_name}\" alias was not found. Maybe you forgot to join it?"
                )));
            };
            let column = column_with_property_path(&alias.entity, path);
            let database = match column {
                Some(i) => alias.entity.columns[i].database.clone(),
                None if state.legacy => {
                    return Err(refuse(format!(
                        "ordering a paginated join by `{key}`, which names no column (TypeORM 0.3.x fails with a TypeError)"
                    )));
                }
                None => match alias.entity.columns.iter().find(|c| c.database == path) {
                    Some(c) => c.database.clone(),
                    None => path.to_owned(),
                },
            };
            let text = format!(
                "{}.{}",
                escape(parent)?,
                escape(&alias_of(alias_name, &database)?)?
            );
            selects.push(text.clone());
            orders.push((text, order.clone()));
        } else if state
            .selects
            .iter()
            .any(|s| s.selection == *key || s.alias.as_deref() == Some(key))
        {
            let text = format!("{}.{}", escape(parent)?, escape(key)?);
            selects.push(text.clone());
            orders.push((text, order.clone()));
        } else {
            selects.push(String::new());
            orders.push((key.clone(), order.clone()));
        }
    }
    Ok((selects.join(", "), orders))
}

/// `skip`/`take` with joins: the distinct primary keys of the page, then the rows of
/// those entities (`None`: the page is empty).
async fn paginate(runner: &Runner, state: &State) -> Result<Option<Results>, Thrown> {
    let (name, entity) = main_alias(state);
    let distinct = escape("distinctAlias")?;
    let (select_string, mut orders) = combined(state, "distinctAlias")?;
    let primary: Vec<&Column> = entity.primary().map(|i| &entity.columns[i]).collect();
    let mut query_selects = Vec::new();
    for column in &primary {
        let column_alias = escape(&alias_of(name, &column.database)?)?;
        if !orders.iter().any(|(k, _)| *k == column_alias) {
            orders.push((
                column_alias.clone(),
                Order {
                    order: "ASC".to_owned(),
                    nulls: None,
                },
            ));
        }
        let ids = alias_of(&format!("ids_{name}"), &column.database)?;
        query_selects.push(format!("{distinct}.{column_alias} AS {}", escape(&ids)?));
    }
    let inner = {
        let mut original = state.clone();
        original.orders.clear();
        select_sql(&original)?
    };
    let mut selection = vec![format!("DISTINCT {}", query_selects.join(", "))];
    if !select_string.is_empty() {
        selection.push(select_string);
    }
    let order = orders
        .iter()
        .map(|(key, order)| format!("{key} {}", order.text()))
        .collect::<Vec<_>>()
        .join(", ");
    let sql = format!(
        "SELECT {} FROM ({inner}) {distinct} ORDER BY {order}{}",
        selection.join(", "),
        limit_offset(state.take, state.skip)
    );
    let page = query(runner, js_trim(&sql), &state.params).await?;
    if page.rows.is_empty() {
        return Ok(None);
    }
    let mut second = state.clone();
    let condition = if primary.len() > 1 {
        let mut any = Vec::new();
        for row in 0..page.rows.len() {
            let mut all = Vec::new();
            for column in &primary {
                let key = format!("orm_distinct_ids_{row}_{}", column.database);
                let ids = alias_of(&format!("ids_{name}"), &column.database)?;
                set_parameter(&mut second, &key, field(&page, row, &ids)?)?;
                all.push(format!("{name}.{}=:{key}", column.property));
            }
            any.push(all.join(" AND "));
        }
        any.join(" OR ")
    } else {
        let column = primary
            .first()
            .ok_or_else(|| refuse("an entity without a primary column"))?;
        let ids_alias = alias_of(&format!("ids_{name}"), &column.database)?;
        let mut ids = Vec::new();
        for row in 0..page.rows.len() {
            ids.push(field(&page, row, &ids_alias)?);
        }
        if ids.iter().all(|id| matches!(id, Value::Number(_))) {
            let list: Vec<String> = ids
                .iter()
                .map(|id| match id {
                    Value::Number(n) => number::to_string(*n),
                    _ => String::new(),
                })
                .collect();
            format!("{name}.{} IN ({})", column.property, list.join(", "))
        } else {
            set_parameter(&mut second, "orm_distinct_ids", Value::array(ids))?;
            format!("{name}.{} IN (:...orm_distinct_ids)", column.property)
        }
    };
    second.extra_where = Some(condition);
    Ok(Some(load(runner, &second).await?))
}

/// `lazyCount()`: the total a page tells, or `None` (count it).
fn lazy_count(state: &State, found: usize) -> Option<f64> {
    if !state.joins.is_empty() && state.limit.is_some() {
        return None;
    }
    let found = found as f64;
    if state.limit.or(state.take) == Some(found) {
        return None;
    }
    let positive = |v: Option<f64>| v.filter(|n| *n > 0.0);
    let (skip, offset) = (positive(state.skip), positive(state.offset));
    if found == 0.0 && (skip.is_some() || offset.is_some()) {
        return None;
    }
    Some(found + offset.or(skip).unwrap_or(0.0))
}

/// `executeCountQuery()`.
async fn count(runner: &Runner, state: &State) -> Result<f64, Thrown> {
    let (name, entity) = main_alias(state);
    let expression = if state.joins.is_empty() {
        "COUNT(1)".to_owned()
    } else {
        let mut columns = Vec::new();
        for i in entity.primary() {
            columns.push(format!(
                "{}.{}",
                escape(name)?,
                escape(&entity.columns[i].database)?
            ));
        }
        format!("COUNT(DISTINCT({}))", columns.join(", "))
    };
    let mut counting = state.clone();
    counting.orders.clear();
    counting.skip = None;
    counting.take = None;
    counting.limit = None;
    counting.offset = None;
    counting.query_entity = false;
    counting.selects = vec![Selection {
        selection: expression,
        alias: Some("cnt".to_owned()),
    }];
    let result = load(runner, &counting).await?;
    if result.rows.is_empty() {
        return Ok(0.0);
    }
    let cnt = field(&result, 0, "cnt")?;
    if !cnt.truthy() {
        return Ok(0.0);
    }
    match js::parse_int(&cnt, false)? {
        Value::Number(n) => Ok(n),
        _ => Ok(f64::NAN),
    }
}

/// `createParameter(value)`: a new `orm_param_<n>`.
fn create_parameter(state: &mut State, value: Value) -> Result<String, Thrown> {
    let name = loop {
        let name = format!("orm_param_{}", state.parameter_index);
        state.parameter_index += 1;
        if !state.params.iter().any(|(k, _)| *k == name) {
            break name;
        }
    };
    set_parameter(state, &name, value)?;
    Ok(format!(":{name}"))
}

fn execute_write(state: State) -> Value {
    match state.kind {
        Kind::Insert => insert(state),
        Kind::Update => {
            let built = update_sql(state.clone());
            persist::run_result(&state.pool, built, |raw, affected| {
                let mut result = Object::instance_of("UpdateResult");
                result.set(JsString::from("generatedMaps"), Value::array(Vec::new()));
                result.set(JsString::from("raw"), raw);
                result.set(JsString::from("affected"), affected);
                Value::from_object(result)
            })
        }
        Kind::Delete => {
            let built = delete_sql(&state);
            persist::run_result(&state.pool, built, |raw, affected| {
                let mut result = Object::instance_of("DeleteResult");
                result.set(JsString::from("raw"), raw);
                result.set(JsString::from("affected"), affected);
                Value::from_object(result)
            })
        }
        Kind::Select => rejected(refuse("`execute()` of a select query builder")),
    }
}

/// `UpdateQueryBuilder.getQueryAndParameters()`.
fn update_sql(mut state: State) -> Result<(String, Vec<Value>), Thrown> {
    let missing = || {
        typeorm_error(
            "UpdateValuesMissingError",
            "Cannot perform update query because update values are not defined. Call \"qb.set(...)\" method to specify updated values.",
        )
    };
    let values = state.values.clone().unwrap_or(Value::Undefined);
    let entries = match &values {
        Value::Null => Vec::new(),
        value @ (Value::Object(_) | Value::Array(_)) => {
            if entity::class_of(value).is_some() {
                return Err(missing());
            }
            objects::own_entries(value)?
                .into_iter()
                .filter(|(_, v)| !matches!(v, Value::Undefined))
                .collect()
        }
        _ => return Err(missing()),
    };
    let entity = Arc::clone(&state.aliases[state.main].entity);
    let mut sets = Vec::new();
    let mut updated: Vec<usize> = Vec::new();
    for (key, value) in &entries {
        let key = key.to_string_lossy();
        if entity.relation(&key).is_some() {
            return Err(persist::refuse_relation("update", &key));
        }
        let Some(index) = entity.columns.iter().position(|c| c.property == key) else {
            return Err(property_not_found(&key, &entity));
        };
        if updated.contains(&index) {
            continue;
        }
        updated.push(index);
        let column = &entity.columns[index];
        let value = persist::persistent(value.clone(), column)?;
        let parameter = create_parameter(&mut state, value)?;
        sets.push(format!("{} = {parameter}", escape(&column.database)?));
    }
    if !sets.is_empty() || entries.is_empty() {
        for (index, column) in entity.columns.iter().enumerate() {
            if column.update_date && !updated.contains(&index) {
                sets.push(format!("{} = CURRENT_TIMESTAMP", escape(&column.database)?));
            }
        }
    }
    if sets.is_empty() {
        return Err(missing());
    }
    let sql = format!(
        "UPDATE {} SET {}{}",
        escape(&entity.table)?,
        sets.join(", "),
        where_expression(&state)?
    );
    let sql = replace_property_names(js_trim(&sql), &state)?;
    escape_parameters(&sql, &state.params)
}

/// `DeleteQueryBuilder.getQueryAndParameters()`.
fn delete_sql(state: &State) -> Result<(String, Vec<Value>), Thrown> {
    let entity = &state.aliases[state.main].entity;
    let sql = format!(
        "DELETE FROM {}{}",
        escape(&entity.table)?,
        where_expression(state)?
    );
    let sql = replace_property_names(js_trim(&sql), state)?;
    escape_parameters(&sql, &state.params)
}

/// `InsertQueryBuilder.execute()`.
fn insert(mut state: State) -> Value {
    let sets = match state.values.clone() {
        Some(Value::Array(items)) => items.borrow().clone(),
        Some(value @ Value::Object(_)) => vec![value],
        _ => {
            return rejected(refuse(
                "`execute()` of an insert without `values()` (TypeORM throws `InsertValuesMissingError`)",
            ));
        }
    };
    let entity = Arc::clone(&state.aliases[state.main].entity);
    if sets.is_empty() {
        return js::async_fn(async move {
            js::await_value(Value::Undefined).await?;
            let mut result = Object::instance_of("InsertResult");
            result.set(JsString::from("identifiers"), Value::array(Vec::new()));
            result.set(JsString::from("generatedMaps"), Value::array(Vec::new()));
            Ok(Value::from_object(result))
        });
    }
    let built = (|| -> Result<(String, Vec<Value>), Thrown> {
        let columns: Vec<&Column> = persist::inserted(&entity).collect();
        if columns.is_empty() {
            return Err(refuse("an insert into an entity without columns to insert"));
        }
        let mut rows = Vec::new();
        for set in &sets {
            if !matches!(set, Value::Object(_)) {
                return Err(refuse("insert values that are no objects"));
            }
            if let Some(relation) = persist::relation_with_value(&entity, set)? {
                return Err(persist::refuse_relation("insert", &relation));
            }
            let mut values = Vec::new();
            for column in &columns {
                let value = if column.virtual_column {
                    Value::Undefined
                } else {
                    persist::persistent(js::get(set, &column.property)?, column)?
                };
                values.push(if matches!(value, Value::Undefined) {
                    "DEFAULT".to_owned()
                } else {
                    create_parameter(&mut state, value)?
                });
            }
            rows.push(format!("({})", values.join(", ")));
        }
        let table = escape(&entity.table)?;
        let alias = state.aliases[state.main].name.clone().unwrap_or_default();
        let mut sql = format!("INSERT INTO {table}");
        if alias != entity.table {
            sql.push_str(&format!(" AS {}", escape(&alias)?));
        }
        let names = columns
            .iter()
            .map(|c| escape(&c.database))
            .collect::<Result<Vec<_>, _>>()?;
        sql.push_str(&format!(
            "({}) VALUES {}",
            names.join(", "),
            rows.join(", ")
        ));
        if state.on_ignore {
            sql.push_str(" ON CONFLICT DO NOTHING ");
        }
        let returning = entity
            .columns
            .iter()
            .filter(|c| c.has_default || c.generated.is_some() || c.create_date || c.update_date)
            .map(|c| escape(&c.database))
            .collect::<Result<Vec<_>, _>>()?;
        if !returning.is_empty() {
            sql.push_str(&format!(" RETURNING {}", returning.join(", ")));
        }
        let sql = replace_property_names(js_trim(&sql), &state)?;
        escape_parameters(&sql, &state.params)
    })();
    let (text, params) = match built {
        Ok(built) => built,
        Err(thrown) => return rejected(thrown),
    };
    let pool = Arc::clone(&state.pool);
    js::async_fn(async move {
        js::await_value(Value::Undefined).await?;
        let runner = Runner::new(&pool);
        let results = runner.query(text, params).await;
        runner.release();
        let results = results?;
        let [result] = results.as_slice() else {
            return Err(refuse("an insert statement with several results"));
        };
        let raw = rows(result)?;
        let mut identifiers = Vec::new();
        let mut maps = Vec::new();
        for (index, set) in sets.iter().enumerate() {
            let map = persist::generated_map_of_row(&entity, result, index, false)?;
            persist::merge_generated(&entity, set, &map)?;
            // `metadata.getEntityIdMap(valueSet)` (null and undefined skipped).
            let mut ids = Object::new();
            for i in entity.primary() {
                let column = &entity.columns[i];
                let value = js::get(set, &column.property)?;
                if !value.is_nullish() {
                    ids.set(JsString::from(column.property.as_str()), value);
                }
            }
            identifiers.push(if ids.is_empty() {
                Value::Undefined
            } else {
                Value::from_object(ids)
            });
            maps.push(persist::map_object(&entity, &map));
        }
        let mut out = Object::instance_of("InsertResult");
        out.set(JsString::from("identifiers"), Value::array(identifiers));
        out.set(JsString::from("generatedMaps"), Value::array(maps));
        out.set(JsString::from("raw"), raw);
        Ok(Value::from_object(out))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn column(property: &str, database: &str, primary: bool) -> Column {
        Column {
            property: property.into(),
            database: database.into(),
            kind: "int".into(),
            primary,
            uuid: false,
            virtual_column: false,
            generated: None,
            nullable: false,
            has_default: false,
            create_date: false,
            update_date: false,
            js_boolean: false,
        }
    }

    fn state(kind: Kind) -> State {
        let blog = Arc::new(Entity {
            name: "Blog".into(),
            table: "blog".into(),
            columns: vec![column("id", "id", true), column("title", "title", false)],
            relations: Vec::new(),
            fields: Vec::new(),
            define_fields: false,
            initialized: false,
        });
        let article = Arc::new(Entity {
            name: "Article".into(),
            table: "article".into(),
            columns: vec![
                column("id", "id", true),
                column("blogId", "blog_id", false),
                column("title", "title", false),
            ],
            relations: vec![entity::Relation {
                property: "blog".into(),
                kind: "many-to-one".into(),
                target: "Blog".into(),
                join_column: Some("blog_id".into()),
                inverse: None,
            }],
            fields: Vec::new(),
            define_fields: false,
            initialized: false,
        });
        State {
            kind,
            pool: pg::Pool::new(pg::Config {
                host: "localhost".into(),
                port: 5432,
                user: "u".into(),
                password: None,
                database: "d".into(),
            }),
            entities: Arc::new(vec![Arc::clone(&article), Arc::clone(&blog)]),
            legacy: false,
            aliases: vec![
                Alias {
                    name: Some("a".into()),
                    entity: article,
                },
                Alias {
                    name: Some("b".into()),
                    entity: blog,
                },
            ],
            main: 0,
            selects: Vec::new(),
            joins: Vec::new(),
            wheres: Vec::new(),
            params: Vec::new(),
            orders: Vec::new(),
            skip: None,
            take: None,
            limit: None,
            offset: None,
            values: None,
            on_ignore: false,
            query_entity: false,
            parameter_index: 0,
            extra_where: None,
            converted: false,
        }
    }

    // Expected texts are what TypeORM 1.1.3's `replacePropertyNamesForTheWholeQuery`
    // returned on Node 26 for the same aliases.
    #[test]
    fn property_names_are_replaced_like_typeorm() {
        let select = state(Kind::Select);
        for (input, expected) in [
            ("a.blogId = :x", "\"a\".\"blog_id\" = :x"),
            ("(a.title=b.title)", "(\"a\".\"title\"=\"b\".\"title\")"),
            ("b.id=a.blog.id", "\"b\".\"id\"=\"a\".\"blog_id\""),
            ("a.blog = 1", "\"a\".\"blog_id\" = 1"),
            ("a.title::text = :t", "a.title::text = :t"),
            (
                "a.missing = 1 AND xa.title = 2",
                "a.missing = 1 AND xa.title = 2",
            ),
            (
                "MAX(a.id), a.id\na.title",
                "MAX(\"a\".\"id\"), a.id\na.title",
            ),
            ("a.id\n(a.title)", "\"a\".\"id\"\n(\"a\".\"title\")"),
            (" =a.title,a.id", " =\"a\".\"title\",a.id"),
            ("a.title(", "a.title("),
            ("title = 1", "title = 1"),
        ] {
            assert_eq!(
                replace_property_names(input, &select).unwrap(),
                expected,
                "{input}"
            );
        }
        assert!(replace_property_names("a.constructor = 1", &select).is_err());
        let update = state(Kind::Update);
        for (input, expected) in [
            ("blogId = :id", "\"blog_id\" = :id"),
            ("a.title = 1", "a.title = 1"),
            ("UPDATE x SET title=1", "UPDATE x SET \"title\"=1"),
        ] {
            assert_eq!(
                replace_property_names(input, &update).unwrap(),
                expected,
                "{input}"
            );
        }
    }

    #[test]
    fn parameters_are_numbered_like_the_postgres_driver() {
        let params = vec![
            ("a".to_owned(), Value::Number(1.0)),
            (
                "list".to_owned(),
                Value::array(vec![Value::str("x"), Value::str("y")]),
            ),
            ("b.c".to_owned(), Value::Bool(true)),
        ];
        let (text, values) = escape_parameters(
            "x = :a AND y IN (:...list) OR z = :a AND w = :b.c AND v = :missing AND t::text = :a. AND :...",
            &params,
        )
        .unwrap();
        assert_eq!(
            text,
            "x = $1 AND y IN ($2, $3) OR z = $1 AND w = $4 AND v = :missing AND t::text = :a. AND :..."
        );
        assert_eq!(values.len(), 4);
        let (text, values) = escape_parameters("x = :a", &[]).unwrap();
        assert_eq!((text.as_str(), values.len()), ("x = :a", 0));
        assert!(escape_parameters("x IN (:...a)", &params).is_err());
    }
}
