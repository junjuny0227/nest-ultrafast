//! `@prisma/client` 7.10.1 with `@prisma/adapter-pg` 7.10.1 on Postgres.
//!
//! A model call goes the way Prisma's client takes it: the JSON-protocol request is
//! parameterized ([`parameterize`], driven by the generated client's
//! `parameterizationSchema`: [`graph`]), compiled by Prisma's own query compiler, the
//! `query-compiler` crate of prisma-engines at the engine hash of Prisma 7.10.1's
//! generated client ([`compiler`]), and the plan is run by a port of Prisma's
//! interpreter ([`plan`], [`records`]) over adapter-pg's conversions on the runtime's Postgres
//! client ([`adapter`]).

pub mod adapter;
pub mod client;
pub mod compiler;
pub mod generators;
pub mod graph;
pub mod parameterize;
pub mod plan;
pub mod records;
pub mod transaction;

use serde_json::Value as J;

use crate::{Outcome, Thrown, Value};

/// A function of the Prisma support that translated code calls ([`client`]).
pub fn call(function: &str, args: Vec<Value>) -> Outcome {
    match function {
        "client" => client::client(args),
        "connect" => client::connect(args),
        "disconnect" => client::disconnect(args),
        "query" => client::query(args),
        "sql" => client::sql(args),
        "join" => client::join(args),
        "rawSql" => client::raw_sql(args),
        "raw" => client::raw(args),
        "rawUnsafe" => client::raw_unsafe(args),
        "transaction" => transaction::transaction(args),
        other => Err(Thrown::unsupported(format!(
            "the package function `prisma.{other}`"
        ))),
    }
}

/// A JavaScript number as a JSON value: an integer when it is one (so `JSON.stringify`
/// and node-pg's `String(n)` read the same text), else a float; NaN and the infinities
/// (JSON `null` in `JSON.stringify`) as null.
pub fn js_number(x: f64) -> J {
    if x.is_finite()
        && x.fract() == 0.0
        && x.abs() < 9_007_199_254_740_992.0
        && !(x == 0.0 && x.is_sign_negative())
    {
        J::from(x as i64)
    } else {
        serde_json::Number::from_f64(x).map_or(J::Null, J::Number)
    }
}

/// `JSON.stringify(value)` of a JSON value, numbers written as JavaScript writes them.
pub fn js_json(value: &J) -> String {
    let mut out = String::new();
    write_json(value, &mut out);
    out
}

fn write_json(value: &J, out: &mut String) {
    match value {
        J::Number(n) => match n.as_i64() {
            Some(i) => out.push_str(&i.to_string()),
            None => out.push_str(&crate::js::number::to_string(
                n.as_f64().unwrap_or(f64::NAN),
            )),
        },
        J::Array(items) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_json(item, out);
            }
            out.push(']');
        }
        J::Object(object) => {
            out.push('{');
            for (i, (key, item)) in object.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push_str(&J::String(key.clone()).to_string());
                out.push(':');
                write_json(item, out);
            }
            out.push('}');
        }
        other => out.push_str(&other.to_string()),
    }
}
