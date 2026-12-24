//! valibot 1 (`packages::valibot`) checked against the real package in a Node.js
//! process: for generated schemas (`v.object`, `v.string`, `v.number`, `v.pipe(schema,
//! v.transform(fn))`, nested) and generated values (each schema's types and every other
//! kind of value: arrays where objects are expected, absent keys, `NaN`, `Infinity`,
//! `undefined`, `null`, strings with quotes and lone surrogates), the result of
//! `schema['~standard'].validate(value)` (the new object of the entries' keys, the
//! transform's value, or the issues) and the messages
//! `StandardSchemaValidationPipe.formatIssueMessages()` of `@nestjs/common` makes of
//! them (`role.name: ...`: valibot's path items printed by their keys).
//!
//! Needs `node` on PATH and the repository's `node_modules` (valibot 1.5.0 in
//! difftest/apps/standard-schema-valibot, @nestjs/common).

mod schema_oracle;

use nest_ultrafast_runtime::{
    js::{self, JsString, Value},
    packages::valibot::{Action, Schema},
    standard_schema::Schema as Standard,
};
use schema_oracle::{Rng, check_all};

/// `wrap` of the Node script: `(x) => ({ wrapped: x, n: typeof x })`.
fn wrap() -> js::Function {
    js::Function::new(|args| {
        let x = args.into_iter().next().unwrap_or(Value::Undefined);
        let kind = match &x {
            Value::Number(_) => "number",
            Value::String(_) => "string",
            Value::Undefined => "undefined",
            Value::Bool(_) => "boolean",
            _ => "object",
        };
        Ok(Value::object(vec![("wrapped", x), ("n", Value::str(kind))]))
    })
}

/// The valibot source of a schema.
fn js(schema: &Schema) -> String {
    match schema {
        Schema::String => "v.string()".to_owned(),
        Schema::Number => "v.number()".to_owned(),
        Schema::Object(entries) => format!(
            "v.object({{ {} }})",
            entries
                .iter()
                .map(|(k, s)| format!(
                    "{}: {}",
                    serde_json::to_string(&k.to_string_lossy()).unwrap(),
                    js(s)
                ))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        Schema::Pipe(inner, actions) => format!(
            "v.pipe({}{})",
            js(inner),
            ", v.transform(wrap)".repeat(actions.len())
        ),
    }
}

fn random_schema(rng: &mut Rng, depth: u32) -> Schema {
    match rng.below(if depth == 0 { 2 } else { 6 }) {
        0 => Schema::String,
        1 => Schema::Number,
        2 => Schema::Pipe(
            Box::new(random_schema(rng, depth - 1)),
            (0..1 + rng.below(2))
                .map(|_| Action::Transform(wrap()))
                .collect(),
        ),
        _ => {
            let mut entries: Vec<(JsString, Schema)> = Vec::new();
            for name in ["id", "firstName", "role", "0", "length", "name"] {
                if rng.below(2) == 0 {
                    entries.push((JsString::from(name), random_schema(rng, depth - 1)));
                }
            }
            // JavaScript's property order: array indices first.
            entries.sort_by_key(|(k, _)| k.array_index().map_or((1, 0), |i| (0, i)));
            Schema::Object(entries)
        }
    }
}

fn value_for(rng: &mut Rng, schema: &Schema, depth: u32) -> Value {
    if rng.below(5) == 0 {
        return rng.value(depth.min(2));
    }
    match schema {
        Schema::String => rng.string(),
        Schema::Number => rng.number(),
        Schema::Pipe(inner, _) => value_for(rng, inner, depth),
        Schema::Object(entries) => {
            let mut out: Vec<(JsString, Value)> = Vec::new();
            for (k, s) in entries {
                if rng.below(6) != 0 {
                    out.push((k.clone(), value_for(rng, s, depth + 1)));
                }
            }
            if rng.below(3) == 0 {
                out.push((JsString::from("password"), rng.string()));
            }
            rng.shuffle(&mut out);
            if rng.below(6) == 0 {
                return Value::array(out.into_iter().map(|(_, v)| v).collect());
            }
            rng.object(out)
        }
    }
}

#[test]
fn valibot_matches_the_package() {
    let mut rng = Rng::new(0x7a1_1b07);
    let user = Schema::Pipe(
        Box::new(Schema::Object(vec![
            (JsString::from("id"), Schema::Number),
            (JsString::from("firstName"), Schema::String),
            (JsString::from("lastName"), Schema::String),
            (
                JsString::from("role"),
                Schema::Object(vec![
                    (JsString::from("id"), Schema::Number),
                    (JsString::from("name"), Schema::String),
                ]),
            ),
        ])),
        vec![Action::Transform(wrap())],
    );
    let mut schemas = vec![user];
    for _ in 0..120 {
        schemas.push(random_schema(&mut rng, 3));
    }
    let mut cases = Vec::new();
    for schema in &schemas {
        let values: Vec<Value> = (0..300).map(|_| value_for(&mut rng, schema, 0)).collect();
        cases.push((js(schema), Standard::Valibot(schema.clone()), values));
    }
    let checked = check_all("valibot", &cases);
    assert!(checked >= 36_000, "{checked} cases");
}
