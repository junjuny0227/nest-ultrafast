//! `Map`, `Set`, their iterators and `util.inspect` of them (M12 slice 3) checked
//! against a real Node.js process on generated programs: random operations with live
//! iteration (`for...of` and `forEach`, the collection changed while it is iterated),
//! SameValueZero keys (`NaN`, `-0`, objects by identity), `new Map` entry errors, and
//! the text `console.log` / Nest's `Logger` print for nested collections and iterators.
//!
//! Needs `node` on PATH.

use std::{
    io::Write,
    process::{Command, Stdio},
};

use nest_ultrafast_runtime::{
    exception::Thrown,
    js::{Object, Value, builtins, inspect, syntax},
};
use serde_json::{Value as Json, json};

fn node(script: &str, input: &Json) -> Json {
    let mut child = Command::new("node")
        .arg("-e")
        .arg(script)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .expect("run node");
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.to_string().as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success(), "node failed");
    serde_json::from_slice(&output.stdout).expect("node prints JSON")
}

/// xorshift64*
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }

    fn pick<'a, T>(&mut self, list: &'a [T]) -> &'a T {
        &list[self.below(list.len() as u64) as usize]
    }
}

/// Keys and values: tokens both sides decode the same way. `o0`/`o1` are two objects
/// made once per program (identity), `-0`, `NaN`, `u` (undefined).
const TOKENS: &[&str] = &[
    "0", "1", "2", "3", "-0", "NaN", "a", "b", "s0", "s1", "o0", "o1", "u", "t", "f", "n",
];

const NODE_PROGRAMS: &str = r#"
const programs = JSON.parse(require('fs').readFileSync(0, 'utf8'));
const out = programs.map((p) => {
  const objects = [{}, {}];
  const table = { '-0': -0, NaN: NaN, u: undefined, o0: objects[0], o1: objects[1], t: true, f: false, n: null, s0: '0', s1: '1' };
  const dec = (t) => (t in table ? table[t] : /^\d+$/.test(t) ? Number(t) : t);
  const enc = (v) => {
    if (Array.isArray(v)) return v.map(enc);
    if (v === objects[0]) return 'o0';
    if (v === objects[1]) return 'o1';
    if (v === undefined) return 'u';
    if (v === null) return 'n';
    if (v === true) return 't';
    if (v === false) return 'f';
    if (typeof v === 'number') return Object.is(v, -0) ? '-0' : String(v);
    return 's:' + v;
  };
  const c = p.set ? new Set(p.init.map(dec)) : new Map(p.init.map((k) => [dec(k), dec(k)]));
  const results = [];
  const apply = (op) => {
    switch (op[0]) {
      case 'set': return p.set ? enc(c.add(dec(op[1])) === c) : enc(c.set(dec(op[1]), dec(op[2])) === c);
      case 'get': return p.set ? enc(c.has(dec(op[1]))) : enc(c.get(dec(op[1])));
      case 'has': return enc(c.has(dec(op[1])));
      case 'delete': return enc(c.delete(dec(op[1])));
      case 'clear': return enc(c.clear());
      case 'size': return enc(c.size);
      case 'iter': {
        const visited = [];
        const it = op[1] === 'keys' ? c.keys() : op[1] === 'values' ? c.values() : op[1] === 'entries' ? c.entries() : c;
        for (const v of it) {
          visited.push(enc(v));
          for (const inner of op[2][visited.length - 1] ?? []) visited.push(apply(inner));
          if (visited.length > 200) break;
        }
        return visited;
      }
      case 'each': {
        const visited = [];
        c.forEach((v, k, self) => {
          visited.push([enc(v), enc(k), self === c]);
          for (const inner of op[1][visited.length - 1] ?? []) visited.push(apply(inner));
        });
        return visited;
      }
    }
  };
  for (const op of p.ops) results.push(apply(op));
  return { results, after: [...c].map(enc), size: enc(c.size) };
});
process.stdout.write(JSON.stringify(out));
"#;

struct Program {
    objects: [Value; 2],
    collection: Value,
    set: bool,
}

impl Program {
    fn dec(&self, token: &str) -> Value {
        match token {
            "-0" => Value::Number(-0.0),
            "NaN" => Value::Number(f64::NAN),
            "u" => Value::Undefined,
            "o0" => self.objects[0].clone(),
            "o1" => self.objects[1].clone(),
            "t" => Value::Bool(true),
            "f" => Value::Bool(false),
            "n" => Value::Null,
            "s0" => Value::str("0"),
            "s1" => Value::str("1"),
            t if t.bytes().all(|b| b.is_ascii_digit()) => Value::Number(t.parse().unwrap()),
            t => Value::str(t),
        }
    }

    fn enc(&self, value: &Value) -> Json {
        match value {
            Value::Array(items) => {
                Json::Array(items.borrow().iter().map(|v| self.enc(v)).collect())
            }
            v if v.strict_equals(&self.objects[0]) => json!("o0"),
            v if v.strict_equals(&self.objects[1]) => json!("o1"),
            Value::Undefined => json!("u"),
            Value::Null => json!("n"),
            Value::Bool(true) => json!("t"),
            Value::Bool(false) => json!("f"),
            Value::Number(n) if *n == 0.0 && n.is_sign_negative() => json!("-0"),
            Value::Number(n) => json!(n.to_string().replace("inf", "Infinity")),
            Value::String(s) => json!(format!("s:{}", s.to_string_lossy())),
            other => panic!("unexpected {other:?}"),
        }
    }

    fn method(&self, name: &str, args: &[Value]) -> Value {
        let owner = if self.set { "Set" } else { "Map" };
        builtins::call(
            &format!("{owner}.prototype.{name}"),
            Some(&self.collection),
            args,
            "c.m",
            &[],
        )
        .unwrap()
    }

    fn apply(&self, op: &Json) -> Json {
        let op = op.as_array().unwrap();
        let token = |i: usize| self.dec(op[i].as_str().unwrap());
        match op[0].as_str().unwrap() {
            "set" if self.set => self.enc(&Value::Bool(
                self.method("add", &[token(1)])
                    .strict_equals(&self.collection),
            )),
            "set" => self.enc(&Value::Bool(
                self.method("set", &[token(1), token(2)])
                    .strict_equals(&self.collection),
            )),
            "get" if self.set => self.enc(&self.method("has", &[token(1)])),
            "get" => self.enc(&self.method("get", &[token(1)])),
            "has" => self.enc(&self.method("has", &[token(1)])),
            "delete" => self.enc(&self.method("delete", &[token(1)])),
            "clear" => self.enc(&self.method("clear", &[])),
            "size" => {
                let size = nest_ultrafast_runtime::js::get(&self.collection, "size").unwrap();
                self.enc(&size)
            }
            "iter" => {
                let source = match op[1].as_str().unwrap() {
                    "self" => self.collection.clone(),
                    kind => self.method(kind, &[]),
                };
                let it = syntax::iterable(&source, None).unwrap();
                let mut visited = Vec::new();
                let mut i = 0.0;
                while syntax::has_next(&it, &Value::Number(i)).unwrap() {
                    let value = syntax::element(&it, &Value::Number(i)).unwrap();
                    i += 1.0;
                    visited.push(self.enc(&value));
                    if let Some(inner) = op[2].get(visited.len() - 1).and_then(Json::as_array) {
                        let start = visited.len();
                        for inner in inner {
                            visited.push(self.apply(inner));
                        }
                        let _ = start;
                    }
                    if visited.len() > 200 {
                        break;
                    }
                }
                Json::Array(visited)
            }
            "each" => {
                let id = if self.set {
                    "Set.prototype.forEach"
                } else {
                    "Map.prototype.forEach"
                };
                let visited = std::cell::RefCell::new(Vec::new());
                let mut callback = |_: usize, args: Vec<Value>| -> Result<Value, Thrown> {
                    let count = {
                        let mut visited = visited.borrow_mut();
                        visited.push(json!([
                            self.enc(&args[0]),
                            self.enc(&args[1]),
                            args[2].strict_equals(&self.collection)
                        ]));
                        visited.len()
                    };
                    if let Some(inner) = op[1].get(count - 1).and_then(Json::as_array) {
                        for inner in inner {
                            let result = self.apply(inner);
                            visited.borrow_mut().push(result);
                        }
                    }
                    Ok(Value::Undefined)
                };
                builtins::call_with(
                    id,
                    Some(&self.collection),
                    &[],
                    "c.forEach",
                    &[],
                    Some(&mut callback),
                )
                .unwrap();
                Json::Array(visited.into_inner())
            }
            other => panic!("unknown op {other}"),
        }
    }
}

fn random_op(rng: &mut Rng, depth: u32) -> Json {
    let token = |rng: &mut Rng| json!(rng.pick(TOKENS));
    match rng.below(if depth == 0 { 12 } else { 8 }) {
        0..=2 => json!(["set", token(rng), token(rng)]),
        3 => json!(["get", token(rng)]),
        4 => json!(["has", token(rng)]),
        5 | 6 => json!(["delete", token(rng)]),
        7 if rng.below(4) == 0 => json!(["clear"]),
        7 => json!(["size"]),
        8 | 9 => {
            let kind = *rng.pick(&["self", "keys", "values", "entries"]);
            let script: Vec<Json> = (0..rng.below(5))
                .map(|_| {
                    Json::Array(
                        (0..rng.below(3))
                            .map(|_| random_op(rng, depth + 1))
                            .collect(),
                    )
                })
                .collect();
            json!(["iter", kind, script])
        }
        _ => {
            let script: Vec<Json> = (0..rng.below(5))
                .map(|_| {
                    Json::Array(
                        (0..rng.below(3))
                            .map(|_| random_op(rng, depth + 1))
                            .collect(),
                    )
                })
                .collect();
            json!(["each", script])
        }
    }
}

#[test]
fn random_programs_match_node() {
    let mut rng = Rng(0x5EED_C011_EC71_0115);
    let programs: Vec<Json> = (0..3000)
        .map(|_| {
            let set = rng.below(2) == 0;
            let init: Vec<Json> = (0..rng.below(6)).map(|_| json!(rng.pick(TOKENS))).collect();
            let ops: Vec<Json> = (0..1 + rng.below(12))
                .map(|_| random_op(&mut rng, 0))
                .collect();
            json!({ "set": set, "init": init, "ops": ops })
        })
        .collect();
    let expected = node(NODE_PROGRAMS, &Json::Array(programs.clone()));
    let mut differ = 0;
    for (program, expected) in programs.iter().zip(expected.as_array().unwrap()) {
        let set = program["set"].as_bool().unwrap();
        let objects = [Value::object(vec![]), Value::object(vec![])];
        let collection = Value::from_object(Object::new_collection(set));
        let p = Program {
            objects,
            collection,
            set,
        };
        for token in program["init"].as_array().unwrap() {
            let k = p.dec(token.as_str().unwrap());
            if set {
                p.method("add", &[k]);
            } else {
                p.method("set", &[k.clone(), k]);
            }
        }
        let results: Vec<Json> = program["ops"]
            .as_array()
            .unwrap()
            .iter()
            .map(|op| p.apply(op))
            .collect();
        let after: Vec<Json> = {
            let it = syntax::iterable(&p.collection, None).unwrap();
            std::iter::from_fn(|| {
                syntax::has_next(&it, &Value::Number(0.0))
                    .unwrap()
                    .then(|| p.enc(&syntax::element(&it, &Value::Number(0.0)).unwrap()))
            })
            .collect()
        };
        let size = nest_ultrafast_runtime::js::get(&p.collection, "size").unwrap();
        let actual = json!({ "results": results, "after": after, "size": p.enc(&size) });
        if &actual != expected {
            differ += 1;
            if differ <= 3 {
                eprintln!("program {program}\n  node {expected}\n  here {actual}");
            }
        }
    }
    assert_eq!(differ, 0, "{differ} of {} programs differ", programs.len());
}

/// A value both sides build from one description: `{ m: [[k, v]] }` a `Map`, `{ s: [..] }`
/// a `Set`, `{ a: [..] }` an array, `{ o: [[key, v]] }` an object, `{ i: desc, kind, skip }`
/// an iterator of the collection `desc` after `skip` steps; strings, numbers, booleans, null.
const NODE_INSPECT: &str = r#"
const util = require('util');
const build = (d) => {
  if (d === null || typeof d !== 'object') return d;
  if ('m' in d) return new Map(d.m.map(([k, v]) => [build(k), build(v)]));
  if ('s' in d) return new Set(d.s.map(build));
  if ('a' in d) return d.a.map(build);
  if ('o' in d) return Object.fromEntries(d.o.map(([k, v]) => [k, build(v)]));
  const it = build(d.i)[d.kind]();
  for (let n = 0; n < d.skip; n++) it.next();
  return it;
};
const input = JSON.parse(require('fs').readFileSync(0, 'utf8'));
process.stdout.write(JSON.stringify(input.map((d) => {
  const v = build(d);
  return [util.inspect(v), util.inspect(v, { depth: 5, compact: false, breakLength: Infinity })];
})));
"#;

fn build(d: &Json) -> Value {
    match d {
        Json::Null => Value::Null,
        Json::Bool(b) => Value::Bool(*b),
        Json::Number(n) => Value::Number(n.as_f64().unwrap()),
        Json::String(s) => Value::str(s),
        Json::Object(o) if o.contains_key("m") || o.contains_key("s") => {
            let set = o.contains_key("s");
            let c = Value::from_object(Object::new_collection(set));
            for e in o[if set { "s" } else { "m" }].as_array().unwrap() {
                if set {
                    builtins::call("Set.prototype.add", Some(&c), &[build(e)], "s.add", &[])
                        .unwrap();
                } else {
                    let pair = e.as_array().unwrap();
                    builtins::call(
                        "Map.prototype.set",
                        Some(&c),
                        &[build(&pair[0]), build(&pair[1])],
                        "m.set",
                        &[],
                    )
                    .unwrap();
                }
            }
            c
        }
        Json::Object(o) if o.contains_key("a") => {
            Value::array(o["a"].as_array().unwrap().iter().map(build).collect())
        }
        Json::Object(o) if o.contains_key("o") => {
            let mut object = Object::new();
            for pair in o["o"].as_array().unwrap() {
                let pair = pair.as_array().unwrap();
                nest_ultrafast_runtime::js::put(
                    &mut object,
                    pair[0].as_str().unwrap(),
                    build(&pair[1]),
                );
            }
            Value::from_object(object)
        }
        Json::Object(o) => {
            let c = build(&o["i"]);
            let owner = if o["i"].get("s").is_some() {
                "Set"
            } else {
                "Map"
            };
            let kind = o["kind"].as_str().unwrap();
            let it = builtins::call(
                &format!("{owner}.prototype.{kind}"),
                Some(&c),
                &[],
                "c.k",
                &[],
            )
            .unwrap();
            for _ in 0..o["skip"].as_u64().unwrap() {
                builtins::call("Iterator.prototype.next", Some(&it), &[], "it.next", &[]).unwrap();
            }
            it
        }
        other => panic!("{other}"),
    }
}

fn random_value(rng: &mut Rng, depth: u32) -> Json {
    let leaf = |rng: &mut Rng| -> Json {
        match rng.below(7) {
            0 => json!(rng.below(1000)),
            1 => json!(-1.5),
            2 => json!(*rng.pick(&[
                "a",
                "key",
                "it's",
                "line\nbreak",
                "a longer string value here"
            ])),
            3 => json!(true),
            4 => Json::Null,
            5 => json!(rng.below(20) as f64 / 4.0),
            _ => json!("x".repeat(rng.below(40) as usize)),
        }
    };
    if depth > 4 || rng.below(3) == 0 {
        return leaf(rng);
    }
    let cap = if rng.below(5) == 0 { 30 } else { 5 };
    let len = rng.below(cap);
    match rng.below(6) {
        0 | 1 => {
            json!({ "m": (0..len).map(|_| json!([random_value(rng, depth + 1), random_value(rng, depth + 1)])).collect::<Vec<_>>() })
        }
        2 => json!({ "s": (0..len).map(|_| random_value(rng, depth + 1)).collect::<Vec<_>>() }),
        3 => json!({ "a": (0..len).map(|_| random_value(rng, depth + 1)).collect::<Vec<_>>() }),
        4 => {
            json!({ "o": (0..len.min(6)).map(|i| json!([format!("k{i}"), random_value(rng, depth + 1)])).collect::<Vec<_>>() })
        }
        _ => {
            let set = rng.below(2) == 0;
            let entries: Vec<Json> = (0..len)
                .map(|_| {
                    if set {
                        random_value(rng, depth + 2)
                    } else {
                        json!([leaf(rng), random_value(rng, depth + 2)])
                    }
                })
                .collect();
            let of = if set {
                json!({ "s": entries })
            } else {
                json!({ "m": entries })
            };
            json!({ "i": of, "kind": *rng.pick(&["keys", "values", "entries"]), "skip": rng.below(3) })
        }
    }
}

#[test]
fn inspect_matches_node() {
    let mut rng = Rng(0x1A5E_C7ED_0000_0003);
    let mut values: Vec<Json> = (0..1500).map(|_| random_value(&mut rng, 0)).collect();
    // Edge cases: empty, depth, more than 100 entries, an exhausted iterator.
    values.push(json!({ "m": [] }));
    values.push(json!({ "s": [] }));
    values.push(json!({ "o": [["a", { "o": [["b", { "o": [["c", { "m": [[1, 2]] }]] }]] }]] }));
    values.push(json!({ "o": [["a", { "o": [["b", { "o": [["c", { "i": { "s": [1] }, "kind": "values", "skip": 0 }]] }]] }]] }));
    values.push(json!({ "m": (0..120).map(|i| json!([i, i])).collect::<Vec<_>>() }));
    values.push(json!({ "s": (0..105).map(|i| json!(i)).collect::<Vec<_>>() }));
    values.push(json!({ "i": { "m": [[1, 2]] }, "kind": "keys", "skip": 1 }));
    values.push(json!({ "i": { "m": (0..103).map(|i| json!([i, i])).collect::<Vec<_>>() }, "kind": "entries", "skip": 0 }));
    let expected = node(NODE_INSPECT, &Json::Array(values.clone()));
    let mut differ = 0;
    for (d, expected) in values.iter().zip(expected.as_array().unwrap()) {
        let value = build(d);
        let actual = json!([
            inspect::inspect(&value).to_string_lossy(),
            inspect::inspect_logged(&value).to_string_lossy()
        ]);
        if &actual != expected {
            differ += 1;
            if differ <= 3 {
                eprintln!("value {d}\n  node {expected}\n  here {actual}");
            }
        }
    }
    assert_eq!(
        differ,
        0,
        "{differ} of {} values print differently",
        values.len()
    );
}

#[test]
fn entry_errors_match_node() {
    let items = [
        Value::Number(1.0),
        Value::Number(-0.0),
        Value::Number(1.5e21),
        Value::Number(f64::NAN),
        Value::Number(-12.25),
        Value::str("ab"),
        Value::str("it's \"q\""),
        Value::str(""),
        Value::Bool(true),
        Value::Null,
        Value::Undefined,
    ];
    let script = r#"
const input = JSON.parse(require('fs').readFileSync(0, 'utf8'));
const dec = (v) => v === 'u' ? undefined : v === '-0' ? -0 : v === 'NaN' ? NaN : v;
process.stdout.write(JSON.stringify(input.map((v) => { try { new Map([dec(v)]); return 'ok'; } catch (e) { return `${e.name}: ${e.message}`; } })));
"#;
    let encoded: Vec<Json> = items
        .iter()
        .map(|v| match v {
            Value::Undefined => json!("u"),
            Value::Number(n) if *n == 0.0 => json!("-0"),
            Value::Number(n) if n.is_nan() => json!("NaN"),
            Value::Number(n) => json!(n),
            Value::String(s) => json!(s.to_string_lossy()),
            Value::Bool(b) => json!(b),
            _ => Json::Null,
        })
        .collect();
    let expected = node(script, &Json::Array(encoded));
    for (item, expected) in items.iter().zip(expected.as_array().unwrap()) {
        let actual = match builtins::call(
            "new Map",
            None,
            &[Value::array(vec![item.clone()])],
            "Map",
            &[],
        ) {
            Err(Thrown::Error(error)) => {
                assert!(error.is_exact(), "the entry error is V8's text exactly");
                error.text().to_owned()
            }
            other => panic!("{other:?}"),
        };
        assert_eq!(json!(actual), *expected);
    }
}
