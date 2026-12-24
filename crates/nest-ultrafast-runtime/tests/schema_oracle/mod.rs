//! What the zod and valibot oracle tests share: a seeded generator of values, the
//! tagged JSON values cross to Node.js in, and the comparison of
//! `schema['~standard'].validate(value)` (the value, or the messages of
//! `StandardSchemaValidationPipe.formatIssueMessages()`) with the real packages.
//!
//! The messages are those of the installed `@nestjs/common`, so the port runs with that
//! release's switches ([`releases`]): the drift workflow's `floor` job installs 12.0.0.

#![allow(dead_code)]

use std::{
    io::{ErrorKind, Write},
    process::{Command, Stdio},
};

use nest_ultrafast_runtime::{
    js::{JsString, Object, Value, number},
    releases::{self, Releases},
    standard_schema::{self, Schema, Validation},
};
use serde_json::{Value as Json, json};

/// xorshift64*
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed)
    }

    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    pub fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    pub fn pick<T: Copy>(&mut self, items: &[T]) -> T {
        items[self.below(items.len())]
    }

    pub fn shuffle<T>(&mut self, items: &mut [T]) {
        for i in (1..items.len()).rev() {
            let j = self.below(i + 1);
            items.swap(i, j);
        }
    }

    pub fn number(&mut self) -> Value {
        Value::Number(self.pick(&[
            0.0,
            -0.0,
            1.0,
            -1.0,
            2.0,
            3.0,
            4.0,
            5.0,
            1.5,
            -2.5,
            0.5,
            42.0,
            1e20,
            -1e300,
            9_007_199_254_740_991.0,
            9_007_199_254_740_992.0,
            -9_007_199_254_740_993.0,
            2f64.powi(60),
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            1e-7,
            123_456_789.123,
        ]))
    }

    pub fn string(&mut self) -> Value {
        let units: Vec<u16> = match self.below(8) {
            0 => vec![],
            1 => "a".encode_utf16().collect(),
            2 => "ab".encode_utf16().collect(),
            3 => "abcd".encode_utf16().collect(),
            4 => "\u{1F600}\u{1F600}".encode_utf16().collect(),
            5 => vec![0xD800, 0x61, 0xDC00],
            6 => "x\"y \u{e9}".encode_utf16().collect(),
            _ => ["a", "b", "x", "y", "lit", "only", "1"][self.below(7)]
                .encode_utf16()
                .collect(),
        };
        Value::String(JsString::from_units(units))
    }

    pub fn object(&mut self, entries: Vec<(JsString, Value)>) -> Value {
        let mut object = Object::new();
        for (k, v) in entries {
            object.set(k, v);
        }
        Value::from_object(object)
    }

    /// Anything.
    pub fn value(&mut self, depth: u32) -> Value {
        match self.below(if depth == 0 { 6 } else { 8 }) {
            0 => Value::Undefined,
            1 => Value::Null,
            2 => Value::Bool(self.below(2) == 0),
            3 => self.number(),
            4 | 5 => self.string(),
            6 => Value::array((0..self.below(4)).map(|_| self.value(depth - 1)).collect()),
            _ => {
                let entries = (0..self.below(4))
                    .map(|_| {
                        let k = ["a", "length", "id", "0", "name"][self.below(5)];
                        (JsString::from(k), self.value(depth - 1))
                    })
                    .collect();
                self.object(entries)
            }
        }
    }
}

/// Values cross as tagged JSON: strings as UTF-16 units, numbers as their text (`-0`
/// kept), objects as ordered entries with whether they have a prototype.
pub fn encode(v: &Value) -> Json {
    match v {
        Value::Undefined => json!({ "u": 1 }),
        Value::Null => Json::Null,
        Value::Bool(b) => json!(b),
        Value::Number(n) if *n == 0.0 && n.is_sign_negative() => json!({ "n": "-0" }),
        Value::Number(n) => json!({ "n": number::to_string(*n) }),
        Value::String(s) => json!({ "s": s.units() }),
        Value::Array(items) => {
            json!({ "a": items.borrow().iter().map(encode).collect::<Vec<_>>() })
        }
        Value::Object(object) => {
            let object = object.borrow();
            let entries: Vec<Json> = object
                .entries()
                .map(|(k, v)| json!([k.units(), encode(v)]))
                .collect();
            json!({ "o": entries, "null": object.has_null_prototype() })
        }
        other => json!({ "other": format!("{other:?}") }),
    }
}

fn units(json: &Json) -> Vec<u16> {
    json.as_array()
        .unwrap()
        .iter()
        .map(|u| u.as_u64().unwrap() as u16)
        .collect()
}

/// `maxErrorMessagesLength` of the second comparison: short enough to cut the messages
/// of many generated values, which the default (1,000,000 characters) never does.
const SHORT: u32 = 120;

/// The switches of the installed `@nestjs/common` that the messages depend on
/// (frontend/lib/versions.mjs `FIXED_IN`). `schemaItemsInTurn` (12.7.0) is the
/// serializer's, which these tests do not run.
fn releases(common: &str) -> Releases {
    let version: Vec<u32> = common
        .split(['.', '-'])
        .take(3)
        .map(|part| part.parse().expect("a version of @nestjs/common"))
        .collect();
    let from = |fixed: [u32; 3]| version[..] >= fixed[..];
    Releases {
        schema_path_keys: from([12, 1, 0]),
        schema_messages_cut: from([12, 5, 0]),
        ..Releases::LATEST
    }
}

fn outcome(schema: &Schema, value: &Value) -> Json {
    match schema.validate(value).unwrap() {
        Validation::Valid(value) => json!({ "value": encode(&value) }),
        Validation::Invalid(issues) => {
            let messages = |max: f64| -> Vec<Vec<u16>> {
                standard_schema::format_issue_messages(&issues, max)
                    .iter()
                    .map(|m| m.units().to_vec())
                    .collect()
            };
            json!({ "messages": messages(1e6), "short": messages(SHORT.into()) })
        }
    }
}

const SCRIPT: &str = r#"
import 'reflect-metadata';
import { createRequire } from 'node:module';
import { existsSync, readFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { StandardSchemaValidationPipe } from '@nestjs/common';
const repo = resolve(process.cwd(), '../..');
const input = JSON.parse(readFileSync(0, 'utf8'));
const lib = input.lib === 'zod'
  ? createRequire(repo + '/difftest/apps/standard-schema-zod/package.json')('zod').z
  : createRequire(repo + '/difftest/apps/standard-schema-valibot/package.json')('valibot');
const str = (u) => String.fromCharCode(...u);
const units = (s) => Array.from({ length: s.length }, (_, i) => s.charCodeAt(i));
const dec = (v) => v === null ? null : typeof v === 'boolean' ? v : 'u' in v ? undefined
  : 'n' in v ? Number(v.n) : 's' in v ? str(v.s) : 'a' in v ? v.a.map(dec)
  : Object.fromEntries(v.o.map(([k, x]) => [str(k), dec(x)]));
const enc = (v) => v === undefined ? { u: 1 } : v === null ? null : typeof v === 'boolean' ? v
  : typeof v === 'number' ? { n: Object.is(v, -0) ? '-0' : String(v) } : typeof v === 'string' ? { s: units(v) }
  : Array.isArray(v) ? { a: v.map(enc) }
  : { o: Object.keys(v).map((k) => [units(k), enc(v[k])]), null: Object.getPrototypeOf(v) === null };
const pipe = new StandardSchemaValidationPipe();
const short = new StandardSchemaValidationPipe({ maxErrorMessagesLength: input.short });
let dir = dirname(createRequire(process.cwd() + '/')
  .resolve('@nestjs/common'));
while (!existsSync(dir + '/package.json')
  || JSON.parse(readFileSync(dir + '/package.json', 'utf8')).name !== '@nestjs/common') dir = dirname(dir);
const common = JSON.parse(readFileSync(dir + '/package.json', 'utf8')).version;
const wrap = (x) => ({ wrapped: x, n: typeof x });
const out = input.cases.map(({ src, values }) => {
  const schema = new Function(input.lib === 'zod' ? 'z' : 'v', 'wrap', 'return ' + src)(lib, wrap);
  return values.map((v) => {
    const result = schema['~standard'].validate(dec(v));
    if (result instanceof Promise) return { async: true };
    return result.issues
      ? { messages: pipe.formatIssueMessages(result.issues).map(units), short: short.formatIssueMessages(result.issues).map(units) }
      : { value: enc(result.value) };
  });
});
process.stdout.write(JSON.stringify({ common, out }));
"#;

fn node(input: &Json) -> Json {
    let mut child = Command::new("node")
        .args(["--input-type=module", "-e", SCRIPT])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .expect("run node");
    if let Err(error) = child
        .stdin
        .take()
        .unwrap()
        .write_all(input.to_string().as_bytes())
        && error.kind() != ErrorKind::BrokenPipe
    {
        panic!("{error}");
    }
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success(), "node failed");
    serde_json::from_slice(&output.stdout).expect("node prints JSON")
}

/// Compares every value of every case (the schema's source for Node, the port's
/// schema, the values) with the package; returns the number of values checked.
pub fn check_all(lib: &str, cases: &[(String, Schema, Vec<Value>)]) -> usize {
    let input = json!({
        "lib": lib,
        "short": SHORT,
        "cases": cases.iter().map(|(src, _, values)| json!({
            "src": src,
            "values": values.iter().map(encode).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
    });
    let answer = node(&input);
    let common = answer["common"].as_str().unwrap();
    let expected = &answer["out"];
    let switches = releases(common);
    let _realm = nest_ultrafast_runtime::realm::enter();
    let mut checked = 0;
    let mut failures = Vec::new();
    for ((src, schema, values), expected) in cases.iter().zip(expected.as_array().unwrap()) {
        for (value, expected) in values.iter().zip(expected.as_array().unwrap()) {
            let got = releases::with(switches, || outcome(schema, value));
            checked += 1;
            if &got != expected {
                failures.push(format!(
                    "{src}\n  value: {}\n  node: {}\n  port: {}",
                    encode(value),
                    readable(expected),
                    readable(&got)
                ));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {checked} differ (@nestjs/common {common}):\n{}",
        failures.len(),
        failures
            .iter()
            .take(12)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
    println!("{lib}: {checked} values, @nestjs/common {common}");
    checked
}

/// The messages as text, for failure reports.
fn readable(outcome: &Json) -> String {
    let text = |messages: &Json| {
        let messages: Vec<String> = messages
            .as_array()
            .unwrap()
            .iter()
            .map(|m| String::from_utf16_lossy(&units(m)))
            .collect();
        messages.join(" | ")
    };
    match outcome.get("messages") {
        Some(messages) => format!("{}\n    short: {}", text(messages), text(&outcome["short"])),
        None => outcome.to_string(),
    }
}
