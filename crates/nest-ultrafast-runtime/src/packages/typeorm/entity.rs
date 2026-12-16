//! TypeORM entity metadata (what `EntityMetadataBuilder` builds from the decorators of
//! the classes in the data source's `entities`), the values that stand for those
//! classes and for TypeORM's find operators, and hydration: `RawSqlResultsToEntityTransformer`
//! turning rows into entities.
//!
//! The frontend reads the decorators (`frontend/lib/packages/typeorm.mjs`) and hands the
//! metadata of every entity class of the application over as JSON: per entity its
//! class name, table name (`DefaultNamingStrategy`), its columns in TypeORM's order (own
//! columns in declaration order, then the virtual join columns its relations add) and
//! its relations. The data source keeps the entities its `entities` option lists.

use std::{collections::HashMap, sync::Arc};

use crate::{
    Outcome,
    exception::Thrown,
    js::{self, JsString, Object, Value, date},
    pg::{self, Results},
};

fn refuse(what: impl Into<String>) -> Thrown {
    Thrown::unsupported(what.into())
}

/// A column of an entity (`ColumnMetadata`).
#[derive(Debug, Clone)]
pub struct Column {
    /// `propertyName` (= `propertyPath`: embedded entities are not supported).
    pub property: String,
    /// `databaseName`.
    pub database: String,
    /// The column type as TypeORM normalized it (`date` hydrates to a string).
    pub kind: String,
    pub primary: bool,
    /// `generationStrategy === 'uuid'` (TypeORM then creates the `uuid-ossp` extension).
    pub uuid: bool,
    /// A join column a relation added (`isVirtual`): selected, never set on the entity.
    pub virtual_column: bool,
    /// `generationStrategy`: `increment` (left out of inserts) or `uuid`.
    pub generated: Option<String>,
    pub nullable: bool,
    /// `column.default !== undefined` (create and update date columns have one).
    pub has_default: bool,
    pub create_date: bool,
    pub update_date: bool,
    /// The column's type is the `Boolean` constructor (`design:type`): writes send 1/0.
    pub js_boolean: bool,
}

/// A relation of an entity (`RelationMetadata`).
#[derive(Debug, Clone)]
pub struct Relation {
    pub property: String,
    /// `many-to-one`, `one-to-many` or `one-to-one`.
    pub kind: String,
    pub target: String,
    /// The database name of its first join column (owner side only).
    pub join_column: Option<String>,
    /// The property of the inverse side (`(book) => book.author`), if it names one.
    pub inverse: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Entity {
    /// The class name: `metadata.name`, `targetName` and the query builder's alias.
    pub name: String,
    pub table: String,
    pub columns: Vec<Column>,
    pub relations: Vec<Relation>,
    /// The fields `new Entity()` defines, in declaration order, when `define_fields`.
    pub fields: Vec<String>,
    pub define_fields: bool,
    /// Some field has an initializer (`new Entity()` would run it).
    pub initialized: bool,
}

impl Entity {
    /// `findColumnWithPropertyPathStrict(path)`: a relation's virtual join column has no
    /// property path of its own (find options reach it through the relation).
    pub fn column(&self, property: &str) -> Option<usize> {
        self.columns
            .iter()
            .position(|c| !c.virtual_column && c.property == property)
    }

    pub fn relation(&self, property: &str) -> Option<&Relation> {
        self.relations.iter().find(|r| r.property == property)
    }

    pub fn primary(&self) -> impl Iterator<Item = usize> + '_ {
        (0..self.columns.len()).filter(|&i| self.columns[i].primary)
    }
}

/// The entities of the application, as the frontend read them.
#[derive(Debug, Default)]
pub struct Metadata {
    pub entities: Vec<Arc<Entity>>,
    /// TypeORM 0.3.x (else 1.x): where some find options behave differently.
    pub legacy: bool,
}

fn text(value: &Value, key: &str) -> Result<String, Thrown> {
    match js::get(value, key)? {
        Value::String(s) => Ok(s.to_string_lossy()),
        _ => Err(refuse(format!("TypeORM metadata without `{key}`"))),
    }
}

fn flag(value: &Value, key: &str) -> Result<bool, Thrown> {
    Ok(matches!(js::get(value, key)?, Value::Bool(true)))
}

fn list(value: &Value, key: &str) -> Result<Vec<Value>, Thrown> {
    match js::get(value, key)? {
        Value::Array(items) => Ok(items.borrow().clone()),
        _ => Ok(Vec::new()),
    }
}

impl Metadata {
    /// The JSON the build wrote (`{ legacy, entities: [...] }`).
    pub fn parse(json: &str) -> Result<Metadata, Thrown> {
        let value = js::json::parse(&JsString::from(json))
            .map_err(|_| refuse("TypeORM metadata that is no JSON"))?;
        let mut entities = Vec::new();
        for entity in list(&value, "entities")? {
            let mut columns = Vec::new();
            for column in list(&entity, "columns")? {
                columns.push(Column {
                    property: text(&column, "property")?,
                    database: text(&column, "database")?,
                    kind: text(&column, "type")?,
                    primary: flag(&column, "primary")?,
                    uuid: flag(&column, "uuid")?,
                    virtual_column: flag(&column, "virtual")?,
                    generated: match js::get(&column, "generated")? {
                        Value::String(s) => Some(s.to_string_lossy()),
                        _ => None,
                    },
                    nullable: flag(&column, "nullable")?,
                    has_default: flag(&column, "hasDefault")?,
                    create_date: flag(&column, "createDate")?,
                    update_date: flag(&column, "updateDate")?,
                    js_boolean: flag(&column, "jsBoolean")?,
                });
            }
            let mut relations = Vec::new();
            for relation in list(&entity, "relations")? {
                relations.push(Relation {
                    property: text(&relation, "property")?,
                    kind: text(&relation, "kind")?,
                    target: text(&relation, "target")?,
                    join_column: match js::get(&relation, "joinColumn")? {
                        Value::String(s) => Some(s.to_string_lossy()),
                        _ => None,
                    },
                    inverse: match js::get(&relation, "inverse")? {
                        Value::String(s) => Some(s.to_string_lossy()),
                        _ => None,
                    },
                });
            }
            entities.push(Arc::new(Entity {
                name: text(&entity, "name")?,
                table: text(&entity, "table")?,
                columns,
                relations,
                fields: list(&entity, "fields")?
                    .iter()
                    .map(|f| match f {
                        Value::String(s) => Ok(s.to_string_lossy()),
                        _ => Err(refuse("TypeORM metadata with a field that is no string")),
                    })
                    .collect::<Result<_, _>>()?,
                define_fields: flag(&entity, "defineFields")?,
                initialized: flag(&entity, "initialized")?,
            }));
        }
        Ok(Metadata {
            entities,
            legacy: flag(&value, "legacy")?,
        })
    }

    pub fn find(&self, name: &str) -> Option<&Arc<Entity>> {
        self.entities.iter().find(|e| e.name == name)
    }
}

/// What stands for an entity class where the application lists it (`entities: [User]`).
const ENTITY_CLASS: &str = "\u{0}typeorm entity class ";

/// The value of an entity class in `entities: [...]` (the frontend allows it only there).
pub fn class_value(name: &str) -> Value {
    Value::from_object(Object::instance_of(&format!("{ENTITY_CLASS}{name}")))
}

/// The entity class a value stands for.
pub fn class_of(value: &Value) -> Option<String> {
    let Value::Object(object) = value else {
        return None;
    };
    let object = object.borrow();
    object
        .class_name()
        .and_then(|name| name.strip_prefix(ENTITY_CLASS))
        .map(str::to_owned)
}

/// A find operator (`In([...])`, `IsNull()`, ...): a `FindOperator` with TypeORM's own
/// fields, so that `JSON.stringify` writes what Node writes (its `"@instanceof"` field
/// holds a Symbol, which JSON leaves out).
#[derive(Debug, Clone)]
pub struct Operator {
    pub kind: String,
    pub value: Value,
    pub use_parameter: bool,
    pub multiple: bool,
}

/// The classes of operators (`\0`: printing them is refused, `js::node::unprintable`,
/// as their `"@instanceof"` field holds a Symbol).
const FIND_OPERATOR: &str = "\u{0}FindOperator";
const EQUAL_OPERATOR: &str = "\u{0}EqualOperator";

fn operator_value(kind: &str, value: Value, use_parameter: bool, multiple: bool) -> Value {
    let class = if kind == "equal" {
        EQUAL_OPERATOR
    } else {
        FIND_OPERATOR
    };
    let mut object = Object::instance_of(class);
    object.set(JsString::from("_type"), Value::str(kind));
    object.set(JsString::from("_value"), value);
    object.set(JsString::from("_useParameter"), Value::Bool(use_parameter));
    object.set(JsString::from("_multipleParameters"), Value::Bool(multiple));
    object.set(JsString::from("_getSql"), Value::Undefined);
    object.set(JsString::from("_objectLiteralParameters"), Value::Undefined);
    Value::from_object(object)
}

/// The operator a value is, if it is one.
pub fn operator_of(value: &Value) -> Option<Operator> {
    let Value::Object(object) = value else {
        return None;
    };
    let object = object.borrow();
    if !matches!(object.class_name(), Some(FIND_OPERATOR | EQUAL_OPERATOR)) {
        return None;
    }
    let get = |key: &str| object.get(&JsString::from(key)).cloned();
    let Some(Value::String(kind)) = get("_type") else {
        return None;
    };
    Some(Operator {
        kind: kind.to_string_lossy(),
        value: get("_value").unwrap_or(Value::Undefined),
        use_parameter: matches!(get("_useParameter"), Some(Value::Bool(true))),
        multiple: matches!(get("_multipleParameters"), Some(Value::Bool(true))),
    })
}

impl Operator {
    /// `FindOperator.child`: the operator it wraps (`Not(In([...]))`).
    pub fn child(&self) -> Option<Operator> {
        operator_of(&self.value)
    }

    /// The `value` getter: a wrapped operator's value.
    pub fn final_value(&self) -> Value {
        match self.child() {
            Some(child) => child.final_value(),
            None => self.value.clone(),
        }
    }

    pub fn final_use_parameter(&self) -> bool {
        self.child()
            .map_or(self.use_parameter, |c| c.final_use_parameter())
    }

    pub fn final_multiple(&self) -> bool {
        self.child().map_or(self.multiple, |c| c.final_multiple())
    }
}

/// A function of `typeorm` the application calls: the find operators, and the value of
/// an entity class in `entities` (`entity`).
pub fn call(function: &str, args: Vec<Value>) -> Outcome {
    let arg = |i: usize| args.get(i).cloned().unwrap_or(Value::Undefined);
    Ok(match function {
        "entity" => match arg(0) {
            Value::String(name) => class_value(&name.to_string_lossy()),
            _ => return Err(refuse("an entity class value without a name")),
        },
        "qb" => return super::qb::call(args),
        "migrations" => match arg(0) {
            Value::String(json) => super::migrate::value(&json.to_string_lossy()),
            _ => return Err(refuse("migrations without their JSON")),
        },
        "In" => operator_value("in", arg(0), true, true),
        "Not" => operator_value("not", arg(0), true, false),
        "IsNull" => operator_value("isNull", Value::Undefined, false, false),
        "LessThan" => operator_value("lessThan", arg(0), true, false),
        "LessThanOrEqual" => operator_value("lessThanOrEqual", arg(0), true, false),
        "MoreThan" => operator_value("moreThan", arg(0), true, false),
        "MoreThanOrEqual" => operator_value("moreThanOrEqual", arg(0), true, false),
        "Like" => operator_value("like", arg(0), true, false),
        "ILike" => operator_value("ilike", arg(0), true, false),
        "Equal" => operator_value("equal", arg(0), true, false),
        "Between" => operator_value("between", Value::array(vec![arg(0), arg(1)]), true, true),
        "And" => operator_value("and", Value::array(args.clone()), true, true),
        "Or" => operator_value("or", Value::array(args.clone()), true, true),
        other => return Err(refuse(format!("the typeorm function `{other}`"))),
    })
}

/// `DateUtils.formatZerolessValue(value, length)`: `String(pad + value).slice(-length)`.
pub(super) fn zeroless(value: i64, length: usize) -> String {
    let text = format!("{}{value}", "0".repeat(length));
    text[text.len() - length..].to_owned()
}

/// `driver.prepareHydratedValue(value, column)` for the column types the build accepts:
/// node-pg already gave booleans, numbers, strings, Dates and parsed JSON; only `date`
/// columns change (`DateUtils.mixedDateToDateString`: the Date's local date, in the only
/// zone node-pg's date parsing is reproduced in, UTC).
pub(super) fn hydrated(value: Value, column: &Column) -> Value {
    if column.kind == "date"
        && let Some(time) = value.date_value()
        && !time.is_nan()
    {
        let f = date::fields(time);
        return Value::str(&format!(
            "{}-{}-{}",
            zeroless(f.year, 4),
            zeroless(f.month + 1, 2),
            zeroless(f.date, 2)
        ));
    }
    value
}

/// `RawSqlResultsToEntityTransformer.transform()` without joins: rows grouped by their
/// primary key (first row of each group, groups in first-seen order), each an instance
/// of the entity class (`Object.create(prototype)`: no field is defined but those set
/// here) with the selected, non-virtual columns in metadata order. A row whose selected
/// columns are all null makes no entity. `selections` lists the selected columns
/// (`None`: the whole entity).
pub fn hydrate(
    entity: &Entity,
    selections: Option<&[usize]>,
    result: &Results,
) -> Result<Vec<Value>, Thrown> {
    hydrate_as(entity, &entity.name, selections, result)
}

/// [`hydrate`] of the columns a query selected under `alias` (`"alias_column"`); rows
/// without the primary columns are an entity each (`row_<index>` groups).
pub fn hydrate_as(
    entity: &Entity,
    alias: &str,
    selections: Option<&[usize]>,
    result: &Results,
) -> Result<Vec<Value>, Thrown> {
    let position: HashMap<&str, usize> = result
        .fields
        .iter()
        .enumerate()
        .map(|(i, (name, _))| (name.as_str(), i))
        .collect();
    let field = |column: &Column| {
        position
            .get(format!("{alias}_{}", column.database).as_str())
            .copied()
    };
    let primary: Vec<usize> = entity
        .primary()
        .filter_map(|i| field(&entity.columns[i]))
        .collect();
    let mut seen = HashMap::new();
    let mut groups: Vec<usize> = Vec::new();
    for (index, row) in result.rows.iter().enumerate() {
        if primary.is_empty() {
            groups.push(index);
            continue;
        }
        let key: Vec<Option<&[u8]>> = primary.iter().map(|&i| row[i].as_deref()).collect();
        if let std::collections::hash_map::Entry::Vacant(slot) = seen.entry(key) {
            slot.insert(index);
            groups.push(index);
        }
    }
    let mut entities = Vec::new();
    for index in groups {
        let row = &result.rows[index];
        let mut object = Object::instance_of(&entity.name);
        let mut has_data = false;
        for (i, column) in entity.columns.iter().enumerate() {
            if column.virtual_column || selections.is_some_and(|s| !s.contains(&i)) {
                continue;
            }
            let Some(at) = field(column) else { continue };
            let value = match &row[at] {
                None => Value::Null,
                Some(bytes) => pg::types::parse(result.fields[at].1, bytes)?,
            };
            // `value !== null` (a JSON `null` in a json column counts as null too).
            if !matches!(value, Value::Null) {
                has_data = true;
            }
            object.set(
                JsString::from(column.property.as_str()),
                hydrated(value, column),
            );
        }
        if has_data {
            entities.push(Value::from_object(object));
        }
    }
    Ok(entities)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn operators_serialize_like_typeorm_and_are_not_printed() {
        let _realm = crate::realm::enter();
        let operator = call("In", vec![Value::array(vec![Value::Number(1.0)])]).unwrap();
        let json = js::json::stringify(&operator).unwrap().unwrap();
        assert_eq!(
            json.to_string_lossy(),
            r#"{"_type":"in","_value":[1],"_useParameter":true,"_multipleParameters":true}"#
        );
        let not = call("Not", vec![operator.clone()]).unwrap();
        let parsed = operator_of(&not).unwrap();
        assert_eq!(parsed.child().unwrap().kind, "in");
        assert!(parsed.final_multiple() && parsed.final_use_parameter());
        let holder = Value::object(vec![("where", Value::object(vec![("id", not)]))]);
        assert!(js::node::unprintable(&holder).is_some());
        assert!(js::node::unprintable(&class_value("User")).is_some());
        assert_eq!(class_of(&class_value("User")).as_deref(), Some("User"));
    }

    #[test]
    fn date_columns_hydrate_like_date_utils() {
        assert_eq!(zeroless(1843, 4), "1843");
        assert_eq!(zeroless(12345, 4), "2345");
        assert_eq!(zeroless(7, 2), "07");
        let column = Column {
            property: "d".into(),
            database: "d".into(),
            kind: "date".into(),
            primary: false,
            uuid: false,
            virtual_column: false,
            generated: None,
            nullable: false,
            has_default: false,
            create_date: false,
            update_date: false,
            js_boolean: false,
        };
        let _realm = crate::realm::enter();
        let value = hydrated(Value::date(-4_102_444_800_000.0), &column);
        let Value::String(text) = value else {
            panic!("no string")
        };
        assert_eq!(text.to_string_lossy(), "1840-01-01");
    }
}
