//! zod 4 (`packages::zod`) checked against the real package in a Node.js process: for
//! generated schemas (`z.object`, `z.string`, `z.number`, `.int()`, `z.boolean`,
//! `z.array`, `z.enum`, `z.literal`, `.optional()`, `.nullable()`, `.min()`/`.max()`)
//! and generated values (each schema's types and every other kind of value: `NaN`,
//! `Infinity`, huge and fractional numbers, `undefined`, `null`, arrays for objects,
//! objects with a `length`, astral and lone-surrogate strings), the result of
//! `schema['~standard'].validate(value)` (the value with unknown keys stripped, or the
//! issues) and the messages `StandardSchemaValidationPipe.formatIssueMessages()` of
//! `@nestjs/common` makes of them.
//!
//! Needs `node` on PATH and the repository's `node_modules` (zod, @nestjs/common).

mod schema_oracle;

use nest_ultrafast_runtime::{
    js::{JsString, Value},
    packages::zod::{Check, Literal, Schema},
    standard_schema::{DATE_NAMES, Schema as Standard},
};
use schema_oracle::{Rng, check_all};

/// The zod source of a schema.
fn js(schema: &Schema) -> String {
    let checks = |checks: &[Check]| -> String {
        checks
            .iter()
            .map(|c| match c {
                Check::Int => ".int()".to_owned(),
                Check::Gte(n) | Check::MinLength(n) => format!(".min({n})"),
                Check::Lte(n) | Check::MaxLength(n) => format!(".max({n})"),
            })
            .collect()
    };
    let text = |s: &JsString| serde_json::to_string(&s.to_string_lossy()).unwrap();
    match schema {
        Schema::String(c) => format!("z.string(){}", checks(c)),
        Schema::Number(c) => format!("z.number(){}", checks(c)),
        Schema::Boolean => "z.boolean()".to_owned(),
        Schema::Object(shape) => format!(
            "z.object({{ {} }})",
            shape
                .iter()
                .map(|(k, v)| format!("{}: {}", text(k), js(v)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        Schema::Array(el, c) => format!("z.array({}){}", js(el), checks(c)),
        Schema::Enum(values) => format!(
            "z.enum([{}])",
            values.iter().map(text).collect::<Vec<_>>().join(", ")
        ),
        Schema::Literal(l) => format!(
            "z.literal({})",
            match l {
                Literal::String(s) => text(s),
                Literal::Number(n) => format!("{n}"),
                Literal::Bool(b) => b.to_string(),
                Literal::Null => "null".to_owned(),
            }
        ),
        Schema::Optional(inner) => format!("{}.optional()", js(inner)),
        Schema::Nullable(inner) => format!("{}.nullable()", js(inner)),
    }
}

/// The shape's keys in JavaScript's property order (array indices first, ascending), as
/// the frontend writes them: zod reads `Object.keys(shape)`.
fn ordered(schema: Schema) -> Schema {
    match schema {
        Schema::Object(shape) => {
            let mut shape: Vec<(JsString, Schema)> =
                shape.into_iter().map(|(k, s)| (k, ordered(s))).collect();
            shape.sort_by_key(|(k, _)| k.array_index().map_or((1, 0), |i| (0, i)));
            Schema::Object(shape)
        }
        Schema::Array(el, checks) => Schema::Array(Box::new(ordered(*el)), checks),
        Schema::Optional(inner) => Schema::Optional(Box::new(ordered(*inner))),
        Schema::Nullable(inner) => Schema::Nullable(Box::new(ordered(*inner))),
        other => other,
    }
}

fn key(k: &str) -> JsString {
    JsString::from(k)
}

/// The schemas: the sample's, then generated ones.
fn schemas(rng: &mut Rng) -> Vec<Schema> {
    let mut out = vec![
        Schema::Object(vec![
            (key("name"), Schema::String(vec![])),
            (key("age"), Schema::Number(vec![Check::Int])),
            (key("breed"), Schema::String(vec![])),
        ]),
        Schema::String(vec![Check::MinLength(2.0), Check::MaxLength(4.0)]),
        Schema::Number(vec![Check::Int, Check::Gte(-3.0), Check::Lte(1e20)]),
        Schema::Number(vec![Check::Gte(0.5), Check::Int]),
        Schema::Array(
            Box::new(Schema::String(vec![Check::MaxLength(1.0)])),
            vec![Check::MinLength(1.0), Check::MaxLength(3.0)],
        ),
        Schema::Array(
            Box::new(Schema::Number(vec![])),
            vec![Check::MaxLength(2.0), Check::MaxLength(1.0)],
        ),
        Schema::Enum(vec![key("a"), key("b")]),
        Schema::Enum(vec![key("only")]),
        Schema::Literal(Literal::Number(4.0)),
        Schema::Literal(Literal::Null),
        Schema::Literal(Literal::Bool(false)),
        Schema::Object(vec![
            (key("a"), Schema::Optional(Box::new(Schema::String(vec![])))),
            (
                key("b"),
                Schema::Nullable(Box::new(Schema::Optional(Box::new(Schema::Number(vec![]))))),
            ),
            (
                key("c"),
                Schema::Optional(Box::new(Schema::Nullable(Box::new(Schema::Boolean)))),
            ),
            (
                key("length"),
                Schema::Optional(Box::new(Schema::Number(vec![]))),
            ),
            (key("0"), Schema::Optional(Box::new(Schema::String(vec![])))),
        ]),
    ];
    for _ in 0..120 {
        out.push(random_schema(rng, 3));
    }
    out
}

fn random_checks(rng: &mut Rng, number: bool) -> Vec<Check> {
    let mut checks = Vec::new();
    for _ in 0..rng.below(3) {
        let n = rng.pick(&[0.0, 1.0, 2.0, 3.0, 5.0, 1.5, -1.0]);
        checks.push(match (number, rng.below(3)) {
            (true, 0) => Check::Int,
            (true, 1) => Check::Gte(n),
            (true, _) => Check::Lte(n),
            (false, 0) => Check::MinLength(n.abs()),
            (false, _) => Check::MaxLength(n.abs()),
        });
    }
    checks
}

fn random_schema(rng: &mut Rng, depth: u32) -> Schema {
    let kind = if depth == 0 {
        rng.below(6)
    } else {
        rng.below(10)
    };
    let schema = match kind {
        0 => Schema::String(random_checks(rng, false)),
        1 => Schema::Number(random_checks(rng, true)),
        2 => Schema::Boolean,
        3 => Schema::Enum(
            (0..1 + rng.below(3))
                .map(|i| key(["x", "y", "z", "\u{1F600}"][i]))
                .collect(),
        ),
        4 => Schema::Literal(match rng.below(4) {
            0 => Literal::String(key("lit")),
            1 => Literal::Number(rng.pick(&[0.0, 1.0, -2.5])),
            2 => Literal::Bool(true),
            _ => Literal::Null,
        }),
        5 => Schema::String(vec![]),
        6 | 7 => Schema::Object(
            (0..1 + rng.below(4))
                .map(|i| {
                    (
                        key(["id", "name", "tags", "nested", "n2"][i]),
                        random_schema(rng, depth - 1),
                    )
                })
                .collect(),
        ),
        _ => Schema::Array(
            Box::new(random_schema(rng, depth - 1)),
            random_checks(rng, false),
        ),
    };
    match rng.below(6) {
        0 => Schema::Optional(Box::new(schema)),
        1 => Schema::Nullable(Box::new(schema)),
        _ => schema,
    }
}

/// A value near what `schema` takes, or anything.
fn value_for(rng: &mut Rng, schema: &Schema, depth: u32) -> Value {
    if rng.below(5) == 0 {
        return rng.value(depth.min(2));
    }
    match schema {
        Schema::String(_) => rng.string(),
        Schema::Number(_) => rng.number(),
        Schema::Boolean => Value::Bool(rng.below(2) == 0),
        Schema::Enum(values) => {
            if rng.below(3) == 0 {
                rng.string()
            } else {
                Value::String(values[rng.below(values.len())].clone())
            }
        }
        Schema::Literal(l) => match l {
            Literal::String(s) => Value::String(s.clone()),
            Literal::Number(n) => Value::Number(*n),
            Literal::Bool(b) => Value::Bool(*b),
            Literal::Null => Value::Null,
        },
        Schema::Optional(inner) => {
            if rng.below(3) == 0 {
                Value::Undefined
            } else {
                value_for(rng, inner, depth)
            }
        }
        Schema::Nullable(inner) => {
            if rng.below(3) == 0 {
                Value::Null
            } else {
                value_for(rng, inner, depth)
            }
        }
        Schema::Object(shape) => {
            let mut entries: Vec<(JsString, Value)> = Vec::new();
            for (k, s) in shape {
                if rng.below(6) != 0 {
                    entries.push((k.clone(), value_for(rng, s, depth + 1)));
                }
            }
            for _ in 0..rng.below(3) {
                entries.push((key(["extra", "length", "z"][rng.below(3)]), rng.value(1)));
            }
            rng.shuffle(&mut entries);
            if rng.below(8) == 0 {
                return Value::array(entries.into_iter().map(|(_, v)| v).collect());
            }
            rng.object(entries)
        }
        Schema::Array(el, _) => Value::array(
            (0..rng.below(5))
                .map(|_| value_for(rng, el, depth + 1))
                .collect(),
        ),
    }
}

/// A schema reading a key of a `Date` that is none of these finds nothing.
#[test]
fn date_prototype_names_are_known() {
    let output = std::process::Command::new("node")
        .args([
            "-p",
            "JSON.stringify(Object.getOwnPropertyNames(Date.prototype).filter((n) => !(n in {})))",
        ])
        .output()
        .expect("run node");
    let names: Vec<String> = serde_json::from_slice(&output.stdout).unwrap();
    assert!(names.len() > 40, "{names:?}");
    for name in names {
        assert!(DATE_NAMES.contains(&name.as_str()), "`{name}`");
    }
}

#[test]
fn zod_matches_the_package() {
    let mut rng = Rng::new(0x5a0d_4e57);
    let schemas: Vec<Schema> = schemas(&mut rng).into_iter().map(ordered).collect();
    let mut cases = Vec::new();
    for schema in &schemas {
        let values: Vec<Value> = (0..300).map(|_| value_for(&mut rng, schema, 0)).collect();
        cases.push((js(schema), Standard::Zod(schema.clone()), values));
    }
    let checked = check_all("zod", &cases);
    assert!(checked >= 39_000, "{checked} cases");
}
