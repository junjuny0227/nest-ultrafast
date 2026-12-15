//! Array methods, `Object.*` and `JSON.stringify` options (M12 slice 4) checked against a
//! real Node.js process on generated inputs: `sort`/`toSorted` with consistent,
//! inconsistent and non-numeric comparators (V8's TimSort: the same comparator calls in
//! the same order, the same result), comparators that change the array, the default
//! order of mixed values, callbacks that change the array they iterate (holes), the
//! other array methods with generated arguments, `JSON.stringify` with an indent and a
//! replacer list or function, and the key order of `Object.fromEntries`/`Object.keys`.
//!
//! Needs `node` on PATH.

use std::{
    cell::{Cell, RefCell},
    io::Write,
    process::{Command, Stdio},
};

use nest_ultrafast_runtime::{
    exception::Thrown,
    js::{JsString, Object, Value, builtins, number, objects},
};
use serde_json::{Value as Json, json};

fn node(script: &str, input: &Json) -> Json {
    let mut child = Command::new("node")
        .arg("-e")
        .arg(format!("{PRELUDE}{script}"))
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

/// Values cross as tokens: `u`, `n`, `t`, `f`, `NaN`, `-0`, `Infinity`, `-Infinity`,
/// `d:<String(number)>`, `s:<UTF-16 units in hex, dot-separated>`, arrays of tokens and
/// `{ o: [[key units, token], ...] }` for plain objects.
const PRELUDE: &str = r#"
const input = JSON.parse(require('fs').readFileSync(0, 'utf8'));
const units = (s) => Array.from({ length: s.length }, (_, i) => s.charCodeAt(i).toString(16)).join('.');
const str = (t) => (t === '' ? '' : String.fromCharCode(...t.split('.').map((h) => parseInt(h, 16))));
const dec = (t) => {
  if (Array.isArray(t)) return t.map(dec);
  if (t !== null && typeof t === 'object') return Object.fromEntries(t.o.map(([k, v]) => [str(k), dec(v)]));
  switch (t) {
    case 'u': return undefined;
    case 'n': return null;
    case 't': return true;
    case 'f': return false;
    case 'NaN': return NaN;
    case '-0': return -0;
    case 'Infinity': return Infinity;
    case '-Infinity': return -Infinity;
  }
  return t.startsWith('d:') ? Number(t.slice(2)) : str(t.slice(2));
};
const enc = (v) => {
  if (Array.isArray(v)) return v.map(enc);
  if (v === undefined) return 'u';
  if (v === null) return 'n';
  if (v === true) return 't';
  if (v === false) return 'f';
  if (typeof v === 'number') {
    if (Number.isNaN(v)) return 'NaN';
    if (Object.is(v, -0)) return '-0';
    if (!Number.isFinite(v)) return String(v);
    return 'd:' + String(v);
  }
  if (typeof v === 'string') return 's:' + units(v);
  return { o: Object.entries(v).map(([k, x]) => [units(k), enc(x)]) };
};
const out = (x) => process.stdout.write(JSON.stringify(x));
"#;

fn units(s: &JsString) -> String {
    s.units()
        .iter()
        .map(|u| format!("{u:x}"))
        .collect::<Vec<_>>()
        .join(".")
}

fn from_units(t: &str) -> JsString {
    if t.is_empty() {
        return JsString::new();
    }
    JsString::from_units(
        t.split('.')
            .map(|h| u16::from_str_radix(h, 16).unwrap())
            .collect(),
    )
}

fn dec(t: &Json) -> Value {
    match t {
        Json::Array(items) => Value::array(items.iter().map(dec).collect()),
        Json::Object(o) => {
            let mut object = Object::new();
            for entry in o["o"].as_array().unwrap() {
                object.set(from_units(entry[0].as_str().unwrap()), dec(&entry[1]));
            }
            Value::from_object(object)
        }
        Json::String(t) => match t.as_str() {
            "u" => Value::Undefined,
            "n" => Value::Null,
            "t" => Value::Bool(true),
            "f" => Value::Bool(false),
            "NaN" => Value::Number(f64::NAN),
            "-0" => Value::Number(-0.0),
            "Infinity" => Value::Number(f64::INFINITY),
            "-Infinity" => Value::Number(f64::NEG_INFINITY),
            t if t.starts_with("d:") => Value::Number(t[2..].parse().unwrap()),
            t => Value::String(from_units(&t[2..])),
        },
        other => panic!("bad token {other}"),
    }
}

fn enc(v: &Value) -> Json {
    match v {
        Value::Array(items) => Json::Array(items.borrow().iter().map(enc).collect()),
        Value::Undefined => json!("u"),
        Value::Null => json!("n"),
        Value::Bool(true) => json!("t"),
        Value::Bool(false) => json!("f"),
        Value::Number(n) if n.is_nan() => json!("NaN"),
        Value::Number(n) if *n == 0.0 && n.is_sign_negative() => json!("-0"),
        Value::Number(n) if n.is_infinite() => {
            json!(if *n > 0.0 { "Infinity" } else { "-Infinity" })
        }
        Value::Number(n) => json!(format!("d:{}", number::to_string(*n))),
        Value::String(s) => json!(format!("s:{}", units(s))),
        Value::Object(object) => json!({
            "o": object
                .borrow()
                .entries()
                .map(|(k, v)| json!([units(k), enc(v)]))
                .collect::<Vec<_>>()
        }),
        other => panic!("unexpected {other:?}"),
    }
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

    fn chance(&mut self, percent: u64) -> bool {
        self.below(100) < percent
    }

    fn pick<'a, T>(&mut self, list: &'a [T]) -> &'a T {
        &list[self.below(list.len() as u64) as usize]
    }
}

fn s(text: impl AsRef<str>) -> Json {
    json!(format!("s:{}", units(&JsString::from(text.as_ref()))))
}

fn d(n: f64) -> Json {
    json!(format!("d:{}", number::to_string(n)))
}

/// Sort keys in a shape TimSort cares about: random, few distinct, runs up and down.
fn keys(rng: &mut Rng, n: usize) -> Vec<i64> {
    let shape = rng.below(6);
    let mut v = 0i64;
    (0..n as i64)
        .map(|i| match shape {
            0 => rng.below(1000) as i64 - 500,
            1 => rng.below(4) as i64,
            2 => {
                if rng.chance(4) {
                    v = rng.below(60) as i64;
                }
                v += 1;
                v
            }
            3 => {
                if rng.chance(4) {
                    v = rng.below(60) as i64 + 100;
                }
                v -= 1;
                v
            }
            4 => {
                if rng.chance(90) {
                    i
                } else {
                    rng.below(n as u64) as i64
                }
            }
            _ => n as i64 - i,
        })
        .collect()
}

fn get(value: &Value, key: &str) -> Value {
    nest_ultrafast_runtime::js::get(value, key).unwrap()
}

fn call(id: &str, this: &Value, args: &[Value]) -> Value {
    builtins::call(id, Some(this), args, "a.m", &[]).unwrap()
}

#[test]
fn sort_matches_v8_timsort_comparator_calls() {
    let mut rng = Rng(0x5eed_0004);
    let answers_domain = [
        d(-1.0),
        d(1.0),
        d(0.0),
        s("x"),
        s("-1"),
        s(" 2 "),
        s("0x10"),
        json!("t"),
        json!("f"),
        json!("n"),
        json!("u"),
        json!("NaN"),
        json!("-0"),
        json!("Infinity"),
        json!("-Infinity"),
        json!([d(3.0)]),
        json!([]),
        d(0.5),
        d(-0.5),
    ];
    let programs: Vec<Json> = (0..3000)
        .map(|i| {
            let n = match i % 4 {
                0 => rng.below(9),
                1 => rng.below(70),
                2 => rng.below(300),
                _ => 60 + rng.below(1200),
            } as usize;
            let consistent = rng.chance(45);
            let answers: Vec<Json> = (0..1 + rng.below(9))
                .map(|_| {
                    if rng.chance(55) {
                        d(*rng.pick(&[-1.0, 1.0]))
                    } else {
                        rng.pick(&answers_domain).clone()
                    }
                })
                .collect();
            let mutate = if n < 200 && rng.chance(8) {
                *rng.pick(&["pop", "push"])
            } else {
                "none"
            };
            json!({
                "items": keys(&mut rng, n),
                "cmp": if consistent { "asc" } else { "table" },
                "answers": answers,
                "copy": rng.chance(30),
                "mutate": mutate,
            })
        })
        .collect();
    // V8 14.6 (Node 26, the oracle) sorts fewer than 8 elements in place by binary
    // insertion alone; older V8 (Node 22/24, CI) runs TimSort's runs there: the same
    // order for a consistent comparator, other calls. Those programs are compared on
    // Node 26 only.
    let answer = node(
        r#"const probe = [];
[3, 2, 1].sort((a, b) => (probe.push(a), a - b));
out({ shortcut: probe.length === 3, results: input.map((p) => {
  if (probe.length !== 3 && !p.copy && p.items.length >= 2 && p.items.length < 8) return null;
  const items = p.items.map((k, id) => ({ k, id }));
  const answers = p.answers.map(dec);
  const calls = [];
  let n = 0;
  const cmp = (a, b) => {
    calls.push(a.id, b.id);
    const i = n++;
    if (p.mutate === 'pop' && i % 3 === 0) items.pop();
    if (p.mutate === 'push' && items.length < p.items.length + 20) items.push({ k: i, id: 100000 + i });
    return p.cmp === 'asc' ? a.k - b.k : answers[i % answers.length];
  };
  const result = p.copy ? items.toSorted(cmp) : items.sort(cmp);
  return { result: result.map((x) => x.id), after: items.map((x) => x.id), same: result === items, calls };
}) });"#,
        &Json::Array(programs.clone()),
    );
    let skipped = answer["results"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r.is_null())
        .count();
    if answer["shortcut"] != true {
        eprintln!(
            "this Node's V8 sorts small arrays without binary insertion: {skipped} programs skipped"
        );
    } else {
        assert_eq!(skipped, 0);
    }
    let mut differ = 0;
    for (p, expected) in programs.iter().zip(answer["results"].as_array().unwrap()) {
        if expected.is_null() {
            continue;
        }
        let element = |k: f64, id: f64| {
            let mut object = Object::new();
            object.set(JsString::from("k"), Value::Number(k));
            object.set(JsString::from("id"), Value::Number(id));
            Value::from_object(object)
        };
        let source: Vec<i64> = serde_json::from_value(p["items"].clone()).unwrap();
        let array = Value::array(
            source
                .iter()
                .enumerate()
                .map(|(id, &k)| element(k as f64, id as f64))
                .collect(),
        );
        let answers: Vec<Value> = p["answers"].as_array().unwrap().iter().map(dec).collect();
        let asc = p["cmp"] == "asc";
        let mutate = p["mutate"].as_str().unwrap();
        let calls = RefCell::new(Vec::new());
        let count = Cell::new(0usize);
        let mut compare = |_: usize, args: Vec<Value>| -> Result<Value, Thrown> {
            let (a, b) = (&args[0], &args[1]);
            calls
                .borrow_mut()
                .push(get(a, "id").to_number().unwrap() as i64);
            calls
                .borrow_mut()
                .push(get(b, "id").to_number().unwrap() as i64);
            let i = count.get();
            count.set(i + 1);
            let len = match &array {
                Value::Array(items) => items.borrow().len(),
                _ => unreachable!(),
            };
            if mutate == "pop" && i.is_multiple_of(3) {
                call("Array.prototype.pop", &array, &[]);
            }
            if mutate == "push" && len < source.len() + 20 {
                nest_ultrafast_runtime::js::push(
                    &array,
                    "a.push",
                    vec![element(i as f64, 100_000.0 + i as f64)],
                )
                .unwrap();
            }
            Ok(if asc {
                Value::Number(get(a, "k").to_number().unwrap() - get(b, "k").to_number().unwrap())
            } else {
                answers[i % answers.len()].clone()
            })
        };
        let id = if p["copy"] == true {
            "Array.prototype.toSorted"
        } else {
            "Array.prototype.sort"
        };
        let result =
            builtins::call_with(id, Some(&array), &[], "a.sort", &[], Some(&mut compare)).unwrap();
        let ids = |v: &Value| -> Json {
            match v {
                Value::Array(items) => Json::Array(
                    items
                        .borrow()
                        .iter()
                        .map(|x| json!(get(x, "id").to_number().unwrap() as i64))
                        .collect(),
                ),
                _ => unreachable!(),
            }
        };
        let actual = json!({
            "result": ids(&result),
            "after": ids(&array),
            "same": result.strict_equals(&array),
            "calls": calls.borrow().clone(),
        });
        if &actual != expected {
            differ += 1;
            if differ <= 3 {
                eprintln!("program {p}\n  node {expected}\n  rust {actual}");
            }
        }
    }
    assert_eq!(differ, 0, "{differ} of {} programs differ", programs.len());
}

fn mixed(rng: &mut Rng) -> Json {
    match rng.below(14) {
        0 => d(rng.below(200) as f64 - 100.0),
        1 => d((rng.below(2000) as f64 - 1000.0) / 8.0),
        2 => s(rng.pick(&[
            "a", "B", "b", "", "aa", "10", "9", "-1", "\u{e9}", "\u{ff5e}",
        ])),
        3 => json!(format!("s:{:x}", 0xD800 + rng.below(0x800))),
        4 => s("\u{1F600}"),
        5 => json!(rng.pick(&["u", "n", "t", "f", "NaN", "-0", "Infinity", "-Infinity"])),
        6 => json!([d(rng.below(20) as f64), s("x")]),
        7 => json!([]),
        8 => d(1e21 * (rng.below(3) as f64 + 1.0)),
        9 => json!({ "o": [] }),
        _ => d(rng.below(30) as f64),
    }
}

#[test]
fn default_sort_order_matches_v8() {
    let mut rng = Rng(0x5eed_0005);
    let programs: Vec<Json> = (0..1500)
        .map(|_| {
            let limit = if rng.chance(50) { 12 } else { 120 };
            let n = rng.below(limit);
            json!({
                "items": (0..n).map(|_| mixed(&mut rng)).collect::<Vec<_>>(),
                "copy": rng.chance(30),
            })
        })
        .collect();
    let expected = node(
        r#"out(input.map((p) => { const items = dec(p.items); return enc(p.copy ? items.toSorted() : items.sort()); }));"#,
        &Json::Array(programs.clone()),
    );
    let mut differ = 0;
    for (p, expected) in programs.iter().zip(expected.as_array().unwrap()) {
        let array = dec(&p["items"]);
        let id = if p["copy"] == true {
            "Array.prototype.toSorted"
        } else {
            "Array.prototype.sort"
        };
        let actual = enc(&call(id, &array, &[]));
        if &actual != expected {
            differ += 1;
            if differ <= 3 {
                eprintln!("program {p}\n  node {expected}\n  rust {actual}");
            }
        }
    }
    assert_eq!(differ, 0, "{differ} of {} programs differ", programs.len());
}

const METHODS: &[&str] = &[
    "forEach",
    "every",
    "flatMap",
    "findLast",
    "findLastIndex",
    "reduce",
    "reduceRight",
];

fn op(rng: &mut Rng) -> Json {
    match rng.below(9) {
        0 | 1 => json!(null),
        2 => json!(["pop"]),
        3 => json!(["shift"]),
        4 => json!(["push", mixed(rng)]),
        5 => json!(["unshift", mixed(rng)]),
        6 => json!(["splice", rng.below(4), rng.below(3)]),
        7 => json!(["fill", mixed(rng)]),
        _ => json!(["reverse"]),
    }
}

#[test]
fn callbacks_that_change_the_array_match_v8() {
    let mut rng = Rng(0x5eed_0006);
    let programs: Vec<Json> = (0..3000)
        .map(|i| {
            let method = METHODS[i % METHODS.len()];
            let n = rng.below(9);
            json!({
                "method": method,
                "items": (0..n).map(|_| mixed(&mut rng)).collect::<Vec<_>>(),
                "script": (0..rng.below(6)).map(|_| op(&mut rng)).collect::<Vec<_>>(),
                "answers": (0..rng.below(4)).map(|_| mixed(&mut rng)).collect::<Vec<_>>(),
                "initial": if rng.chance(40) { json!(null) } else { json!([mixed(&mut rng)]) },
            })
        })
        .collect();
    let expected = node(
        r#"out(input.map((p) => {
  const items = dec(p.items);
  const answers = dec(p.answers);
  const seen = [];
  const step = (fallback) => {
    const op = p.script[seen.length - 1];
    if (op) {
      if (op[0] === 'pop') items.pop();
      else if (op[0] === 'shift') items.shift();
      else if (op[0] === 'push') items.push(dec(op[1]));
      else if (op[0] === 'unshift') items.unshift(dec(op[1]));
      else if (op[0] === 'splice') items.splice(op[1], op[2]);
      else if (op[0] === 'fill') items.fill(dec(op[1]));
      else items.reverse();
    }
    return answers.length === 0 ? fallback : answers[(seen.length - 1) % answers.length];
  };
  const cb = (v, i, a) => { seen.push([enc(v), i, a === items]); return step(v); };
  const red = (acc, v, i, a) => { seen.push([enc(acc), enc(v), i, a === items]); return step(i); };
  let result;
  try {
    if (p.method === 'reduce' || p.method === 'reduceRight') {
      result = p.initial === null ? items[p.method](red) : items[p.method](red, dec(p.initial[0]));
    } else {
      result = items[p.method](cb);
    }
  } catch (e) {
    return { error: String(e), seen };
  }
  return { result: enc(result), after: enc(items), seen };
}));"#,
        &Json::Array(programs.clone()),
    );
    let mut differ = 0;
    for (p, expected) in programs.iter().zip(expected.as_array().unwrap()) {
        let array = dec(&p["items"]);
        let answers: Vec<Value> = p["answers"].as_array().unwrap().iter().map(dec).collect();
        let script = p["script"].as_array().unwrap();
        let method = p["method"].as_str().unwrap();
        let seen = RefCell::new(Vec::new());
        let step = |fallback: Value| -> Value {
            let n = seen.borrow().len();
            if let Some(op) = script.get(n - 1).and_then(Json::as_array) {
                let arg = |i: usize| dec(&op[i]);
                match op[0].as_str().unwrap() {
                    "pop" => call("Array.prototype.pop", &array, &[]),
                    "shift" => call("Array.prototype.shift", &array, &[]),
                    "push" => {
                        nest_ultrafast_runtime::js::push(&array, "a.push", vec![arg(1)]).unwrap()
                    }
                    "unshift" => call("Array.prototype.unshift", &array, &[arg(1)]),
                    "splice" => call(
                        "Array.prototype.splice",
                        &array,
                        &[
                            Value::Number(op[1].as_f64().unwrap()),
                            Value::Number(op[2].as_f64().unwrap()),
                        ],
                    ),
                    "fill" => call("Array.prototype.fill", &array, &[arg(1)]),
                    _ => call("Array.prototype.reverse", &array, &[]),
                };
            }
            if answers.is_empty() {
                fallback
            } else {
                answers[(n - 1) % answers.len()].clone()
            }
        };
        let reduce = method.starts_with("reduce");
        let mut callback = |_: usize, args: Vec<Value>| -> Result<Value, Thrown> {
            if reduce {
                seen.borrow_mut().push(json!([
                    enc(&args[0]),
                    enc(&args[1]),
                    args[2].to_number().unwrap() as i64,
                    args[3].strict_equals(&array)
                ]));
                Ok(step(args[2].clone()))
            } else {
                seen.borrow_mut().push(json!([
                    enc(&args[0]),
                    args[1].to_number().unwrap() as i64,
                    args[2].strict_equals(&array)
                ]));
                Ok(step(args[0].clone()))
            }
        };
        let initial: Vec<Value> = match &p["initial"] {
            Json::Array(v) if reduce => vec![dec(&v[0])],
            _ => Vec::new(),
        };
        let result = builtins::call_with(
            &format!("Array.prototype.{method}"),
            Some(&array),
            &initial,
            "a.m",
            &[],
            Some(&mut callback),
        );
        let actual = match result {
            Ok(result) => {
                json!({ "result": enc(&result), "after": enc(&array), "seen": seen.borrow().clone() })
            }
            Err(Thrown::Error(error)) => {
                json!({ "error": error.text(), "seen": seen.borrow().clone() })
            }
            Err(other) => panic!("{other:?}"),
        };
        if &actual != expected {
            differ += 1;
            if differ <= 3 {
                eprintln!("program {p}\n  node {expected}\n  rust {actual}");
            }
        }
    }
    assert_eq!(differ, 0, "{differ} of {} programs differ", programs.len());
}

#[test]
fn array_methods_match_v8_on_generated_arguments() {
    let mut rng = Rng(0x5eed_0007);
    let methods: &[(&str, &[usize])] = &[
        ("at", &[0, 1]),
        ("concat", &[0, 1, 2]),
        ("fill", &[1, 2, 3]),
        ("flat", &[0, 1]),
        ("includes", &[1, 2]),
        ("indexOf", &[1, 2]),
        ("lastIndexOf", &[1, 2]),
        ("join", &[0, 1]),
        ("pop", &[0]),
        ("shift", &[0]),
        ("unshift", &[0, 1, 2]),
        ("reverse", &[0]),
        ("toReversed", &[0]),
        ("slice", &[0, 1, 2]),
        ("splice", &[1, 2, 3, 4]),
    ];
    let arg = |rng: &mut Rng| -> Json {
        match rng.below(4) {
            0 => d(rng.below(14) as f64 - 7.0),
            1 => d((rng.below(40) as f64 - 20.0) / 4.0),
            2 => json!([mixed(rng), json!([mixed(rng), json!([d(1.0)])])]),
            _ => mixed(rng),
        }
    };
    let programs: Vec<Json> = (0..4000)
        .map(|_| {
            let (method, counts) = *rng.pick(methods);
            let count = *rng.pick(counts);
            json!({
                "method": method,
                "items": (0..rng.below(8)).map(|_| if rng.chance(15) { json!([mixed(&mut rng), json!([mixed(&mut rng)])]) } else { mixed(&mut rng) }).collect::<Vec<_>>(),
                "args": (0..count).map(|_| arg(&mut rng)).collect::<Vec<_>>(),
            })
        })
        .collect();
    let expected = node(
        r#"out(input.map((p) => {
  const items = dec(p.items);
  const result = items[p.method](...dec(p.args));
  return { result: enc(result), after: enc(items), same: result === items };
}));"#,
        &Json::Array(programs.clone()),
    );
    let mut differ = 0;
    for (p, expected) in programs.iter().zip(expected.as_array().unwrap()) {
        let array = dec(&p["items"]);
        let args: Vec<Value> = p["args"].as_array().unwrap().iter().map(dec).collect();
        let result = call(
            &format!("Array.prototype.{}", p["method"].as_str().unwrap()),
            &array,
            &args,
        );
        let actual = json!({ "result": enc(&result), "after": enc(&array), "same": result.strict_equals(&array) });
        if &actual != expected {
            differ += 1;
            if differ <= 3 {
                eprintln!("program {p}\n  node {expected}\n  rust {actual}");
            }
        }
    }
    assert_eq!(differ, 0, "{differ} of {} programs differ", programs.len());
}

fn json_value(rng: &mut Rng, depth: u32) -> Json {
    let r = rng.below(10);
    if depth > 2 || r < 4 {
        return mixed(rng);
    }
    if r < 7 {
        return Json::Array(
            (0..rng.below(4))
                .map(|_| json_value(rng, depth + 1))
                .collect(),
        );
    }
    let names = ["a", "b", "xa", "1", "0", "z", "x", "10", "\u{e9}"];
    let mut entries: Vec<Json> = Vec::new();
    for _ in 0..rng.below(5) {
        let key = units(&JsString::from(*rng.pick(&names)));
        if entries.iter().any(|e| e[0] == key.as_str()) {
            continue;
        }
        entries.push(json!([key, json_value(rng, depth + 1)]));
    }
    json!({ "o": entries })
}

#[test]
fn json_stringify_options_match_v8() {
    let mut rng = Rng(0x5eed_0008);
    let spaces = [
        d(2.0),
        d(0.0),
        d(-1.0),
        d(10.0),
        d(11.0),
        d(4.7),
        json!("NaN"),
        json!("Infinity"),
        s("\t"),
        s(""),
        s("--"),
        s("12345678901234"),
        json!("n"),
        json!("u"),
        json!("t"),
        json!([d(2.0)]),
    ];
    let programs: Vec<Json> = (0..3000)
        .map(|_| {
            let replacer = match rng.below(4) {
                0 => json!("none"),
                1 => json!({ "list": (0..rng.below(5)).map(|_| match rng.below(4) {
                    0 => d(rng.below(3) as f64),
                    1 => json!("t"),
                    _ => s(rng.pick(&["a", "b", "x", "1", "z", "a"])),
                }).collect::<Vec<_>>() }),
                _ => json!(rng.pick(&["double", "drop", "wrap", "root", "key", "same"])),
            };
            json!({ "value": json_value(&mut rng, 0), "space": rng.pick(&spaces).clone(), "replacer": replacer })
        })
        .collect();
    let expected = node(
        r#"out(input.map((p) => {
  const keys = [];
  const rule = (k, v) => {
    keys.push(units(k));
    switch (p.replacer) {
      case 'double': return typeof v === 'number' ? v * 2 : v;
      case 'drop': return k.startsWith('x') ? undefined : v;
      case 'wrap': return typeof v === 'string' && k !== '0' ? [v] : v;
      case 'root': return k === '' ? { wrapped: v } : v;
      case 'key': return k === '' ? v : k;
      default: return v;
    }
  };
  const replacer = p.replacer === 'none' ? null : typeof p.replacer === 'object' ? dec(p.replacer.list) : rule;
  const text = JSON.stringify(dec(p.value), replacer, dec(p.space));
  return { text: text === undefined ? 'u' : units(text), keys };
}));"#,
        &Json::Array(programs.clone()),
    );
    let mut differ = 0;
    for (p, expected) in programs.iter().zip(expected.as_array().unwrap()) {
        let keys = RefCell::new(Vec::new());
        let rule = p["replacer"].as_str().unwrap_or("list");
        let mut replace = |_: usize, args: Vec<Value>| -> Result<Value, Thrown> {
            let (k, v) = (args[0].to_js_string().unwrap(), args[1].clone());
            keys.borrow_mut().push(json!(units(&k)));
            Ok(match rule {
                "double" => match v {
                    Value::Number(n) => Value::Number(n * 2.0),
                    v => v,
                },
                "drop" if k.units().first() == Some(&u16::from(b'x')) => Value::Undefined,
                "wrap" if matches!(v, Value::String(_)) && !k.eq_str("0") => Value::array(vec![v]),
                "root" if k.is_empty() => {
                    let mut o = Object::new();
                    o.set(JsString::from("wrapped"), v);
                    Value::from_object(o)
                }
                "key" if !k.is_empty() => Value::String(k),
                _ => v,
            })
        };
        let value = dec(&p["value"]);
        let space = dec(&p["space"]);
        let text = match rule {
            "none" => objects::json_stringify(&[value, Value::Null, space], None),
            "list" => objects::json_stringify(&[value, dec(&p["replacer"]["list"]), space], None),
            _ => objects::json_stringify(&[value, space], Some(&mut replace)),
        }
        .unwrap();
        let actual = json!({
            "text": match &text { Value::String(t) => json!(units(t)), _ => json!("u") },
            "keys": keys.borrow().clone(),
        });
        if &actual != expected {
            differ += 1;
            if differ <= 3 {
                eprintln!("program {p}\n  node {expected}\n  rust {actual}");
            }
        }
    }
    assert_eq!(differ, 0, "{differ} of {} programs differ", programs.len());
}

#[test]
fn object_key_order_matches_v8() {
    let mut rng = Rng(0x5eed_0009);
    let names = [
        "b",
        "2",
        "a",
        "1",
        "-1",
        "01",
        "4294967294",
        "4294967295",
        "1.5",
        "10",
        "__proto__",
        " 3",
        "0",
        "007",
        "1e3",
        "9007199254740993",
    ];
    let programs: Vec<Json> = (0..2000)
        .map(|_| {
            let entries: Vec<Json> = (0..rng.below(10))
                .map(|_| {
                    let key = if rng.chance(20) {
                        d(rng.below(20) as f64)
                    } else {
                        s(rng.pick(&names))
                    };
                    json!([key, mixed(&mut rng)])
                })
                .collect();
            json!({ "entries": entries, "probe": s(rng.pick(&names)) })
        })
        .collect();
    let expected = node(
        r#"out(input.map((p) => {
  const o = Object.fromEntries(dec(p.entries));
  return { keys: enc(Object.keys(o)), values: enc(Object.values(o)), entries: enc(Object.entries(o)), has: Object.hasOwn(o, dec(p.probe)) };
}));"#,
        &Json::Array(programs.clone()),
    );
    let mut differ = 0;
    for (p, expected) in programs.iter().zip(expected.as_array().unwrap()) {
        let object = objects::object_function("fromEntries", &[dec(&p["entries"])]).unwrap();
        let f = |name: &str| objects::object_function(name, std::slice::from_ref(&object)).unwrap();
        let has = objects::object_function("hasOwn", &[object.clone(), dec(&p["probe"])]).unwrap();
        let actual = json!({ "keys": enc(&f("keys")), "values": enc(&f("values")), "entries": enc(&f("entries")), "has": has.truthy() });
        if &actual != expected {
            differ += 1;
            if differ <= 3 {
                eprintln!("program {p}\n  node {expected}\n  rust {actual}");
            }
        }
    }
    assert_eq!(differ, 0, "{differ} of {} programs differ", programs.len());
}
