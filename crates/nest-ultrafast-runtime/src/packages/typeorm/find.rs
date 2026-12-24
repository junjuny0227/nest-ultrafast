//! The SQL `SelectQueryBuilder` writes for the find options of TypeORM 1.1.3 (and
//! 0.3.31, which writes the same for these forms) on the postgres driver, without
//! joins: `setFindOptions()` (`applyFindOptions`: `buildSelect`, `buildWhere`,
//! `buildOrder`, `skip`/`take`) followed by `getMany()`/`getOne()`, `getCount()` or
//! `getExists()`.
//!
//! Property names become `"Alias"."column"` (`replacePropertyNamesForTheWholeQuery`),
//! parameters `$1, $2, ...` in the order they appear in the statement
//! (`escapeQueryWithParameters`); an `ORDER BY` of a column that a `select` option
//! picked uses the column's alias (`createOrderByExpression`). What would join a
//! relation (`relations`, a where or order on a relation's columns) is refused.

use crate::{
    exception::Thrown,
    js::{self, Value, number, objects},
};

use super::entity::{Entity, Operator, operator_of};

fn refuse(what: impl Into<String>) -> Thrown {
    Thrown::unsupported(what.into())
}

/// A `TypeORMError` (or a subclass, by name) with its exact text.
pub fn typeorm_error(name: &str, message: &str) -> Thrown {
    Thrown::exact_error(format!("{name}: {message}"))
}

pub(super) fn property_not_found(path: &str, entity: &Entity) -> Thrown {
    typeorm_error(
        "EntityPropertyNotFoundError",
        &format!(
            "Property \"{path}\" was not found in \"{}\". Make sure your query is correct.",
            entity.name
        ),
    )
}

/// What a query builder executes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Execute {
    /// `getMany()` / `getOne()`.
    Entities,
    /// `getCount()`.
    Count,
    /// `getExists()`.
    Exists,
}

/// A statement and its parameters, with the columns a `select` option picked (`None`:
/// the whole entity).
pub struct Statement {
    pub text: String,
    pub params: Vec<Value>,
    pub selections: Option<Vec<usize>>,
}

pub(super) fn escape(name: &str) -> Result<String, Thrown> {
    if name.contains('"') {
        return Err(refuse(format!(
            "the identifier `{name}` (TypeORM's postgres driver does not escape quotes in it)"
        )));
    }
    Ok(format!("\"{name}\""))
}

/// `DriverUtils.buildAlias()`: postgres shortens aliases over 63 characters with a hash.
pub(super) fn alias_of(alias: &str, column: &str) -> Result<String, Thrown> {
    let name = format!("{alias}_{column}");
    if name.len() > 63 {
        return Err(refuse(format!(
            "the column alias `{name}`, longer than postgres's 63 characters (TypeORM shortens it with a hash)"
        )));
    }
    Ok(name)
}

/// An option of the find options (`options[key]`; nothing when there are no options).
fn option(options: &Value, key: &str) -> Result<Value, Thrown> {
    match options {
        Value::Undefined | Value::Null => Ok(Value::Undefined),
        Value::Object(_) => js::get(options, key),
        _ => Err(refuse("find options that are no object")),
    }
}

/// The own enumerable properties `for (const key in value)` visits, for an object.
fn entries(value: &Value, what: &str) -> Result<Vec<(String, Value)>, Thrown> {
    match value {
        Value::Object(_) => Ok(objects::own_entries(value)?
            .into_iter()
            .map(|(k, v)| (k.to_string_lossy(), v))
            .collect()),
        _ => Err(refuse(format!("a `{what}` find option that is no object"))),
    }
}

/// `QueryBuilder.normalizeNumber()` + `validateNumericInput()` of `skip`/`take`.
fn numeric(label: &str, value: &Value) -> Result<Option<f64>, Thrown> {
    let n = match value {
        Value::Null => return Ok(None),
        Value::Number(n) => *n,
        Value::String(s) => number::from_js_string(s),
        Value::Bool(b) => f64::from(u8::from(*b)),
        _ => return Err(refuse(format!("a `{label}` find option of this type"))),
    };
    if n.is_nan() {
        return Err(typeorm_error(
            "TypeORMError",
            &format!("Provided \"{label}\" value is not a number. Please provide a numeric value."),
        ));
    }
    Ok(Some(n))
}

/// Builds the statement of one find call: `options` are its find options (`where`
/// only for the `...By` methods), `take_one` is `findOne`'s `take: 1`.
pub fn statement(
    entity: &Entity,
    legacy: bool,
    options: &Value,
    execute: Execute,
    take_one: bool,
) -> Result<Statement, Thrown> {
    let alias = entity.name.as_str();
    // Options TypeORM applies that are not reproduced.
    for key in [
        "join",
        "cache",
        "lock",
        "comment",
        "loadRelationIds",
        "relationLoadStrategy",
        "listeners",
        "options",
    ] {
        if !matches!(option(options, key)?, Value::Undefined) {
            return Err(refuse(format!(
                "the `{key}` find option (not supported yet)"
            )));
        }
    }
    if option(options, "transaction")?.truthy() {
        return Err(refuse("the `transaction` find option (not supported yet)"));
    }
    match option(options, "relations")? {
        Value::Undefined | Value::Null => {}
        Value::Array(items) if items.borrow().is_empty() => {}
        _ => {
            return Err(refuse(
                "the `relations` find option (joins are not supported yet)",
            ));
        }
    }
    // `withDeleted` and `loadEagerRelations` change nothing without a delete date column
    // or eager relations, which the build refuses.

    // `buildSelect()`
    let mut selected: Vec<usize> = Vec::new();
    let select = option(options, "select")?;
    if select.truthy() {
        if matches!(select, Value::Array(_)) {
            return Err(refuse(
                "a `select` find option that is an array (TypeORM 1.x rejects it, 0.3.x reads it differently)",
            ));
        }
        for (key, value) in entries(&select, "select")? {
            if matches!(value, Value::Undefined | Value::Bool(false)) {
                continue;
            }
            match entity.column(&key) {
                Some(i) => selected.push(i),
                None if entity.relation(&key).is_some() => {
                    return Err(refuse(format!(
                        "selecting the relation `{key}` (joins are not supported yet)"
                    )));
                }
                None => return Err(property_not_found(&key, entity)),
            }
        }
    }
    let selections = (!selected.is_empty()).then(|| selected.clone());

    // `buildWhere()`
    let mut conditions = Where {
        entity,
        legacy,
        params: Vec::new(),
    };
    let where_ = option(options, "where")?;
    let condition = if where_.truthy() {
        conditions.build(&where_)?
    } else {
        String::new()
    };
    let where_sql = if condition.is_empty() {
        String::new()
    } else if condition.starts_with('(') {
        format!(" WHERE {condition}")
    } else {
        format!(" WHERE ({condition})")
    };
    let table = format!("{} {}", escape(&entity.table)?, escape(alias)?);

    // `buildOrder()` + `createOrderByExpression()`
    let mut orders: Vec<String> = Vec::new();
    let order = option(options, "order")?;
    if order.truthy() {
        for (key, value) in entries(&order, "order")? {
            if matches!(value, Value::Undefined) {
                continue;
            }
            let Some(i) = entity.column(&key) else {
                if entity.relation(&key).is_some() {
                    return Err(refuse(format!(
                        "ordering by the relation `{key}` (joins are not supported yet)"
                    )));
                }
                return Err(property_not_found(&key, entity));
            };
            let (direction, nulls) = match &value {
                Value::Object(_) => (js::get(&value, "direction")?, js::get(&value, "nulls")?),
                Value::Null => {
                    return Err(refuse(format!("the order `null` of `{key}`")));
                }
                Value::Array(_) => {
                    return Err(refuse(format!("an array as the order of `{key}`")));
                }
                other => (other.clone(), Value::Undefined),
            };
            let descending = match &direction {
                Value::String(s) => matches!(s.to_string_lossy().as_str(), "DESC" | "desc"),
                Value::Number(n) => *n == -1.0,
                _ => false,
            };
            let nulls = match &nulls {
                Value::Undefined | Value::Null => "",
                Value::String(s) => match s.to_string_lossy().to_lowercase().as_str() {
                    "first" => " NULLS FIRST",
                    "last" => " NULLS LAST",
                    _ => "",
                },
                _ => {
                    return Err(refuse(format!(
                        "a `nulls` order of `{key}` that is no string"
                    )));
                }
            };
            let column = &entity.columns[i];
            let path = if selected.contains(&i) {
                escape(&alias_of(alias, &column.database)?)?
            } else {
                format!("{}.{}", escape(alias)?, escape(&column.database)?)
            };
            orders.push(format!(
                "{path} {}{nulls}",
                if descending { "DESC" } else { "ASC" }
            ));
        }
    }

    // `skip()` / `take()` -> `createLimitOffsetExpression()` (no joins: LIMIT/OFFSET).
    let skip = match option(options, "skip")? {
        Value::Undefined => None,
        value => numeric("skip", &value)?,
    };
    let take = if take_one {
        Some(1.0)
    } else {
        match option(options, "take")? {
            Value::Undefined => None,
            value => numeric("take", &value)?,
        }
    };
    let limit = match (take, skip) {
        (Some(l), Some(o)) => format!(
            " LIMIT {} OFFSET {}",
            number::to_string(l),
            number::to_string(o)
        ),
        (Some(l), None) => format!(" LIMIT {}", number::to_string(l)),
        (None, Some(o)) => format!(" OFFSET {}", number::to_string(o)),
        (None, None) => String::new(),
    };

    // `getCount()`/`getExists()` drop the order and the limits they read.
    match execute {
        Execute::Count => {
            if selections.is_some() {
                return Err(refuse(
                    "`count()` with a `select` find option (TypeORM counts DISTINCT selected columns)",
                ));
            }
            return Ok(Statement {
                text: format!("SELECT COUNT(1) AS \"cnt\" FROM {table}{where_sql}"),
                params: conditions.params,
                selections: None,
            });
        }
        Execute::Exists => {
            return Ok(Statement {
                text: format!(
                    "SELECT 1 AS \"row_exists\" FROM (SELECT 1 AS dummy_column) \"dummy_table\" WHERE EXISTS (SELECT 1 FROM {table}{where_sql}) LIMIT 1"
                ),
                params: conditions.params,
                selections: None,
            });
        }
        Execute::Entities => {}
    }

    // `createSelectExpression()`: the selected columns (else every column), then the
    // primary columns a partial selection left out.
    let mut columns: Vec<usize> = match &selections {
        Some(list) => list.clone(),
        None => (0..entity.columns.len()).collect(),
    };
    for i in entity.primary() {
        if !columns.contains(&i) {
            columns.push(i);
        }
    }
    let mut parts = Vec::new();
    for i in columns {
        let column = &entity.columns[i];
        parts.push(format!(
            "{}.{} AS {}",
            escape(alias)?,
            escape(&column.database)?,
            escape(&alias_of(alias, &column.database)?)?
        ));
    }
    let order_sql = if orders.is_empty() {
        String::new()
    } else {
        format!(" ORDER BY {}", orders.join(", "))
    };
    Ok(Statement {
        text: format!(
            "SELECT {} FROM {table}{where_sql}{order_sql}{limit}",
            parts.join(", ")
        ),
        params: conditions.params,
        selections,
    })
}

/// `buildWhere()` and `getWherePredicateCondition()`/`createWhereConditionExpression()`.
pub(super) struct Where<'a> {
    pub(super) entity: &'a Entity,
    pub(super) legacy: bool,
    pub(super) params: Vec<Value>,
}

impl Where<'_> {
    pub(super) fn parameter(&mut self, value: Value) -> String {
        self.params.push(value);
        format!("${}", self.params.len())
    }

    fn build(&mut self, where_: &Value) -> Result<String, Thrown> {
        crate::stack::check()?;
        let alias = self.entity.name.clone();
        let condition = if let Value::Array(items) = where_ {
            let items = items.borrow().clone();
            let mut parts = Vec::new();
            for item in items {
                let condition = crate::stack::room(|| self.build(&item))?;
                if !condition.is_empty() {
                    parts.push(format!("({condition})"));
                }
            }
            parts.join(" OR ")
        } else {
            let mut ands = Vec::new();
            for (key, value) in entries(where_, "where")? {
                let column = self.entity.column(&key);
                let relation = self.entity.relation(&key).cloned();
                if column.is_none() && relation.is_none() {
                    return Err(property_not_found(&key, self.entity));
                }
                if matches!(value, Value::Undefined) {
                    if self.legacy {
                        continue;
                    }
                    return Err(typeorm_error(
                        "TypeORMError",
                        &format!(
                            "Undefined value encountered in property '{alias}.{key}' of a where condition. Set 'invalidWhereValuesBehavior.undefined' to 'ignore' in connection options to skip properties with undefined values."
                        ),
                    ));
                }
                if matches!(value, Value::Null) {
                    if self.legacy {
                        continue;
                    }
                    return Err(typeorm_error(
                        "TypeORMError",
                        &format!(
                            "Null value encountered in property '{alias}.{key}' of a where condition. To match with SQL NULL, the IsNull() operator must be used. Set 'invalidWhereValuesBehavior.null' to 'ignore' or 'sql-null' in connection options to skip or handle null values."
                        ),
                    ));
                }
                if let Some(i) = column {
                    let path = format!(
                        "{}.{}",
                        escape(&alias)?,
                        escape(&self.entity.columns[i].database)?
                    );
                    let value = match operator_of(&value) {
                        Some(op) if op.kind == "equal" => op.final_value(),
                        _ => value,
                    };
                    ands.push(self.predicate(&path, &value)?);
                    continue;
                }
                let relation = relation.expect("a relation");
                let operator = operator_of(&value);
                let owner = matches!(relation.kind.as_str(), "many-to-one" | "one-to-one");
                match (operator, &relation.join_column) {
                    (Some(op), Some(join))
                        if owner
                            && !matches!(
                                op.kind.as_str(),
                                "moreThan" | "lessThan" | "moreThanOrEqual" | "lessThanOrEqual"
                            ) =>
                    {
                        let path = format!("{}.{}", escape(&alias)?, escape(join)?);
                        ands.push(self.predicate(&path, &value)?);
                    }
                    _ => {
                        return Err(refuse(format!(
                            "a where condition on the relation `{key}` (TypeORM joins it or counts it; not supported yet)"
                        )));
                    }
                }
            }
            if ands.is_empty() {
                String::new()
            } else {
                format!("({})", ands.join(") AND ("))
            }
        };
        Ok(if condition.is_empty() {
            condition
        } else {
            format!("({condition})")
        })
    }

    /// `createWhereConditionExpression(getWherePredicateCondition(path, value))`.
    pub(super) fn predicate(&mut self, path: &str, value: &Value) -> Result<String, Thrown> {
        let Some(op) = operator_of(value) else {
            let p = self.parameter(value.clone());
            return Ok(format!("{path} = {p}"));
        };
        self.operator(path, &op)
    }

    fn operator(&mut self, path: &str, op: &Operator) -> Result<String, Thrown> {
        let kind = op.kind.as_str();
        match kind {
            "not" => {
                if let Some(child) = op.child() {
                    return Ok(format!("NOT({})", self.operator(path, &child)?));
                }
                let p = self.parameter(op.final_value());
                return Ok(format!("{path} != {p}"));
            }
            "and" | "or" => {
                let Value::Array(items) = &op.value else {
                    return Err(refuse(format!("`{kind}` of no array")));
                };
                let items = items.borrow().clone();
                let mut parts = Vec::new();
                for item in items {
                    parts.push(self.predicate(path, &item)?);
                }
                let joiner = if kind == "and" { " AND " } else { " OR " };
                return Ok(format!("({})", parts.join(joiner)));
            }
            _ => {}
        }
        // The operator's parameters, in order.
        let mut values: Vec<Value> = Vec::new();
        if op.final_use_parameter() {
            let value = op.final_value();
            if op.final_multiple() {
                let Value::Array(items) = &value else {
                    return Err(refuse(format!(
                        "a `{kind}` find operator whose value is no array"
                    )));
                };
                values = items.borrow().clone();
            } else {
                values.push(value);
            }
        }
        let one = |this: &mut Self, values: &[Value]| -> Result<String, Thrown> {
            match values {
                [value] => Ok(this.parameter(value.clone())),
                _ => Err(refuse(format!(
                    "the `{kind}` find operator with these values"
                ))),
            }
        };
        Ok(match kind {
            "lessThan" => format!("{path} < {}", one(self, &values)?),
            "lessThanOrEqual" => format!("{path} <= {}", one(self, &values)?),
            "moreThan" => format!("{path} > {}", one(self, &values)?),
            "moreThanOrEqual" => format!("{path} >= {}", one(self, &values)?),
            "equal" => format!("{path} = {}", one(self, &values)?),
            "ilike" => format!("{path} ILIKE {}", one(self, &values)?),
            "like" => format!("{path} LIKE {}", one(self, &values)?),
            "between" => {
                if values.len() != 2 {
                    return Err(refuse("`Between` without two values"));
                }
                let a = self.parameter(values[0].clone());
                let b = self.parameter(values[1].clone());
                format!("{path} BETWEEN {a} AND {b}")
            }
            "in" => {
                if values.is_empty() {
                    "0=1".to_owned()
                } else {
                    let list: Vec<String> = values.into_iter().map(|v| self.parameter(v)).collect();
                    format!("{path} IN ({})", list.join(", "))
                }
            }
            "isNull" => format!("{path} IS NULL"),
            other => {
                return Err(refuse(format!(
                    "the `{other}` find operator (not supported yet)"
                )));
            }
        })
    }
}

/// `JSON.stringify(criteria, null, 4)` of `EntityNotFoundError`'s message.
pub fn criteria_text(criteria: &Value) -> Result<String, Thrown> {
    match objects::json_stringify(&[criteria.clone(), Value::Null, Value::Number(4.0)], None) {
        Ok(Value::String(text)) => Ok(text.to_string_lossy()),
        Ok(Value::Undefined) => Ok("undefined".to_owned()),
        _ => Err(refuse(
            "`EntityNotFoundError`'s criteria that `JSON.stringify` cannot write",
        )),
    }
}
