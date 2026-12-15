//! The built-ins of `js::builtins` (M12) checked against a real Node.js process on
//! generated inputs: string methods, the case mapping table, `toFixed`/`toPrecision`
//! (ties round up on the exact value), `toString(radix)` (V8's digit generation),
//! `Math.round`/`max`/`min`, `parseFloat` and the URI functions.
//!
//! Needs `node` on PATH. The case table is Node 26's (Unicode 18.0): against a Node with
//! another Unicode version only code points that Node leaves unmapped may differ.

use std::{
    io::Write,
    process::{Command, Stdio},
};

use nest_ultrafast_runtime::{
    exception::Thrown,
    js::{JsString, Prototype, Value, builtins, number, string_methods},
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

/// Values cross the process boundary tagged: strings as UTF-16 units (lone surrogates
/// survive), numbers as their bits (`-0` and the last bit survive).
const PRELUDE: &str = r#"
const input = JSON.parse(require('fs').readFileSync(0, 'utf8'));
const bits = (n) => { const b = new DataView(new ArrayBuffer(8)); b.setFloat64(0, n); return b.getBigUint64(0).toString(16).padStart(16, '0'); };
const fromBits = (h) => { if (h === 'NaN') return NaN; const b = new DataView(new ArrayBuffer(8)); b.setBigUint64(0, BigInt('0x' + h)); return b.getFloat64(0); };
const decode = (v) => v === null ? null : typeof v === 'boolean' ? v : 'u' in v ? undefined : 's' in v ? String.fromCharCode(...v.s) : fromBits(v.n);
const encode = (v) => v === undefined ? { u: 1 } : v === null ? null : typeof v === 'boolean' ? v
  : typeof v === 'string' ? { s: Array.from({ length: v.length }, (_, i) => v.charCodeAt(i)) }
  : Array.isArray(v) ? { a: v.map(encode) } : Number.isNaN(v) ? { n: 'NaN' } : { n: bits(v) };
const attempt = (f) => { try { return encode(f()); } catch (e) { return { e: `${e.name}: ${e.message}` }; } };
const out = (v) => process.stdout.write(JSON.stringify(v));
"#;

fn encode(v: &Value) -> Json {
    match v {
        Value::Undefined => json!({ "u": 1 }),
        Value::Null => Json::Null,
        Value::Bool(b) => json!(b),
        Value::String(s) => json!({ "s": s.units() }),
        Value::Number(n) if n.is_nan() => json!({ "n": "NaN" }),
        Value::Number(n) => json!({ "n": format!("{:016x}", n.to_bits()) }),
        Value::Array(items) => {
            json!({ "a": items.borrow().iter().map(encode).collect::<Vec<_>>() })
        }
        other => panic!("unexpected result {other:?}"),
    }
}

fn number_value(n: f64) -> Json {
    encode(&Value::Number(n))
}

/// What `builtins::call` gives, encoded like Node's side (`{ e }` for a throw).
fn run(id: &str, this: Option<&Value>, args: &[Value]) -> Json {
    match builtins::call(id, this, args, "x.f", &[Prototype::String]) {
        Ok(value) => encode(&value),
        Err(Thrown::Error(error)) => json!({ "e": error.text() }),
        Err(other) => panic!("{id}: {other:?}"),
    }
}

/// xorshift64*, enough to spread inputs without a dependency.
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
}

/// Doubles that probe rounding: ties (k + 0.5, k / 2^n), decimals near ties
/// (`1.005`), tiny and huge magnitudes, random bit patterns.
fn interesting_numbers(rng: &mut Rng, count: usize) -> Vec<f64> {
    let mut values = vec![
        0.0,
        -0.0,
        0.5,
        1.5,
        2.5,
        -0.5,
        -2.5,
        1.005,
        1.45,
        2.675,
        8.345,
        0.05,
        0.15,
        0.25,
        0.35,
        0.95,
        1e21,
        9.99e20,
        1e-7,
        5e-324,
        1.7976931348623157e308,
        0.49999999999999994,
        4503599627370495.5,
        9007199254740993.0,
        123.456,
        -1.25,
        99.995,
    ];
    while values.len() < count {
        values.push(match rng.below(5) {
            0 => f64::from_bits(rng.next()),
            1 => (rng.below(2000) as f64 - 1000.0) + 0.5,
            2 => rng.below(1 << 20) as f64 / (1u64 << rng.below(20)) as f64,
            3 => rng.below(1_000_000) as f64 * 10f64.powi(rng.below(30) as i32 - 20),
            _ => (rng.below(100_000) as f64 + 0.5) / 10f64.powi(rng.below(8) as i32),
        });
    }
    values
        .into_iter()
        .filter(|v| v.is_finite())
        // A third of them negative.
        .map(|v| if v.to_bits() % 3 == 0 { -v } else { v })
        .collect()
}

#[test]
fn number_formatting_matches_v8() {
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    let values = interesting_numbers(&mut rng, 3000);
    let mut calls = Vec::new();
    for (i, &x) in values.iter().enumerate() {
        let fixed = [0, 1, 2, 3, 5, 10, 20, (i % 101) as u32];
        for d in fixed {
            calls.push(("Number.prototype.toFixed", x, f64::from(d)));
        }
        for p in [1, 2, 3, 7, 17, 21, (i % 100) as u32 + 1] {
            calls.push(("Number.prototype.toPrecision", x, f64::from(p)));
        }
        for r in [2, 3, 8, 16, 36, (i % 35) as u32 + 2] {
            calls.push(("Number.prototype.toString", x, f64::from(r)));
        }
    }
    let input: Vec<Json> = calls
        .iter()
        .map(|(id, x, arg)| {
            json!([
                id.rsplit('.').next().unwrap(),
                number_value(*x),
                number_value(*arg)
            ])
        })
        .collect();
    let expected = node(
        &format!("{PRELUDE}out(input.map(([m, x, a]) => attempt(() => decode(x)[m](decode(a)))));"),
        &json!(input),
    );
    let mut failures = Vec::new();
    for ((id, x, arg), expected) in calls.iter().zip(expected.as_array().unwrap()) {
        let actual = run(id, Some(&Value::Number(*x)), &[Value::Number(*arg)]);
        if &actual != expected {
            failures.push(format!("{x:e}.{id}({arg}): {actual} != Node's {expected}"));
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {} differ:\n{}",
        failures.len(),
        calls.len(),
        failures[..failures.len().min(20)].join("\n")
    );
}

#[test]
fn math_matches_v8() {
    let mut rng = Rng(0x1234_5678_9ABC_DEF1);
    let values = interesting_numbers(&mut rng, 2000);
    let ids = [
        "Math.round",
        "Math.floor",
        "Math.ceil",
        "Math.trunc",
        "Math.abs",
        "Math.sign",
        "Math.sqrt",
    ];
    let mut calls: Vec<(&str, Vec<f64>)> = Vec::new();
    for &x in &values {
        for id in ids {
            calls.push((id, vec![x]));
        }
    }
    let zeros = [
        0.0,
        -0.0,
        f64::NAN,
        1.0,
        -1.0,
        f64::INFINITY,
        f64::NEG_INFINITY,
    ];
    for &a in &zeros {
        for &b in &zeros {
            calls.push(("Math.max", vec![a, b]));
            calls.push(("Math.min", vec![a, b]));
            calls.push(("Math.max", vec![a, b, -0.0]));
            calls.push(("Math.min", vec![b, a, 0.0]));
        }
    }
    calls.push(("Math.max", vec![]));
    calls.push(("Math.min", vec![]));
    let input: Vec<Json> = calls
        .iter()
        .map(|(id, args)| {
            json!([
                id.trim_start_matches("Math."),
                args.iter().map(|a| number_value(*a)).collect::<Vec<_>>()
            ])
        })
        .collect();
    let expected = node(
        &format!(
            "{PRELUDE}out(input.map(([m, args]) => attempt(() => Math[m](...args.map(decode)))));"
        ),
        &json!(input),
    );
    for ((id, args), expected) in calls.iter().zip(expected.as_array().unwrap()) {
        let args: Vec<Value> = args.iter().map(|a| Value::Number(*a)).collect();
        assert_eq!(&run(id, None, &args), expected, "{id}({args:?})");
    }
}

/// A random string from pieces that matter to string methods: ASCII, white space,
/// `$` patterns, an astral character, a lone surrogate, Greek sigma and its context.
fn random_string(rng: &mut Rng) -> String {
    const PIECES: &[&str] = &[
        "a", "b", "ab", ",", "-", " ", "\t", "\u{a0}", "\u{feff}", "$", "$&", "$'", "$`", "$$",
        "$1", "😀", "\u{3a3}", "\u{391}", "\u{301}", "\u{ad}", "'", "ß", "İ", "ﬁ", "Ǆ", "\u{2028}",
        "x",
    ];
    let len = rng.below(7);
    (0..len)
        .map(|_| PIECES[rng.below(PIECES.len() as u64) as usize])
        .collect()
}

fn random_arg(rng: &mut Rng) -> Value {
    match rng.below(12) {
        0 => Value::Undefined,
        1 => Value::Null,
        2 => Value::Bool(rng.below(2) == 0),
        3 => Value::Number(rng.below(12) as f64 - 4.0),
        4 => Value::Number((rng.below(40) as f64 - 20.0) / 4.0),
        5 => Value::Number(
            [
                f64::NAN,
                f64::INFINITY,
                f64::NEG_INFINITY,
                -0.0,
                4294967296.0,
                -1.0,
            ][rng.below(6) as usize],
        ),
        6 => Value::str(&(rng.below(10) as i64 - 3).to_string()),
        _ => Value::String(JsString::from(random_string(rng))),
    }
}

#[test]
fn string_methods_match_v8() {
    let mut rng = Rng(0xDEAD_BEEF_CAFE_F00D);
    let methods = [
        "at",
        "charAt",
        "charCodeAt",
        "codePointAt",
        "concat",
        "endsWith",
        "includes",
        "indexOf",
        "lastIndexOf",
        "padEnd",
        "padStart",
        "repeat",
        "replace",
        "replaceAll",
        "slice",
        "split",
        "startsWith",
        "substr",
        "substring",
        "toLowerCase",
        "toUpperCase",
        "trim",
        "trimEnd",
        "trimStart",
        "toString",
        "valueOf",
    ];
    let mut calls = Vec::new();
    for i in 0..12_000 {
        let method = methods[i % methods.len()];
        let mut s = random_string(&mut rng);
        if rng.below(10) == 0 {
            s.push('\u{fffd}');
        }
        let mut this = JsString::from(s);
        if rng.below(15) == 0 {
            // A lone surrogate.
            let mut units = this.units().to_vec();
            units.insert(rng.below(units.len() as u64 + 1) as usize, 0xD83D);
            this = JsString::from_units(units);
        }
        let argc = rng.below(3) as usize;
        let mut args: Vec<Value> = (0..argc).map(|_| random_arg(&mut rng)).collect();
        // Huge counts and lengths only throw; keep most of them small.
        if matches!(method, "repeat" | "padStart" | "padEnd")
            && let Some(Value::Number(n)) = args.first()
            && n.abs() > 64.0
            && n.is_finite()
        {
            args[0] = Value::Number(3.0);
        }
        calls.push((method, Value::String(this), args));
    }
    let input: Vec<Json> = calls
        .iter()
        .map(|(m, this, args)| {
            json!([m, encode(this), args.iter().map(encode).collect::<Vec<_>>()])
        })
        .collect();
    let expected = node(
        &format!(
            "{PRELUDE}out(input.map(([m, s, args]) => attempt(() => decode(s)[m](...args.map(decode)))));"
        ),
        &json!(input),
    );
    let mut failures = Vec::new();
    for ((method, this, args), expected) in calls.iter().zip(expected.as_array().unwrap()) {
        let actual = run(&format!("String.prototype.{method}"), Some(this), args);
        if &actual != expected {
            failures.push(format!(
                "{this:?}.{method}({args:?}): {actual} != Node's {expected}"
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {} differ:\n{}",
        failures.len(),
        calls.len(),
        failures[..failures.len().min(20)].join("\n")
    );
}

#[test]
fn case_table_matches_node_on_every_code_point() {
    let (version, expected) = {
        let result = node(
            &format!(
                "{PRELUDE}const r = []; for (let cp = 0; cp < 0x110000; cp++) {{ if (cp >= 0xd800 && cp <= 0xdfff) continue; const s = String.fromCodePoint(cp); const u = s.toUpperCase(), l = s.toLowerCase(); if (u !== s || l !== s) r.push([cp, [...u].map((c) => c.codePointAt(0)), [...l].map((c) => c.codePointAt(0))]); }} out([process.versions.unicode, r]);"
            ),
            &json!(null),
        );
        (result[0].as_str().unwrap().to_owned(), result[1].clone())
    };
    let mapped: std::collections::HashMap<u32, (Vec<u32>, Vec<u32>)> = expected
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| {
            let points = |v: &Json| {
                v.as_array()
                    .unwrap()
                    .iter()
                    .map(|c| c.as_u64().unwrap() as u32)
                    .collect::<Vec<u32>>()
            };
            (
                entry[0].as_u64().unwrap() as u32,
                (points(&entry[1]), points(&entry[2])),
            )
        })
        .collect();
    let same_version = version == string_methods::UNICODE;
    let mut newer = 0;
    for cp in (0..0x11_0000u32).filter(|cp| !(0xD800..=0xDFFF).contains(cp)) {
        let s = JsString::from(char::from_u32(cp).unwrap().to_string());
        let points = |v: Value| match v {
            Value::String(s) => String::from_utf16(s.units())
                .unwrap()
                .chars()
                .map(u32::from)
                .collect::<Vec<u32>>(),
            _ => unreachable!(),
        };
        let ours = (
            points(string_methods::change_case(&s, true)),
            points(string_methods::change_case(&s, false)),
        );
        let theirs = mapped.get(&cp).cloned().unwrap_or((vec![cp], vec![cp]));
        if ours != theirs {
            // An older Unicode: a mapping Node 26 has that this Node does not have yet.
            assert!(
                !same_version && !mapped.contains_key(&cp),
                "U+{cp:04X}: {ours:?} != Node {version}'s {theirs:?}"
            );
            newer += 1;
        }
    }
    eprintln!(
        "case table (Unicode {}) vs Node's Unicode {version}: {newer} code points mapped only by the newer version",
        string_methods::UNICODE
    );
}

#[test]
fn final_sigma_and_mixed_strings_match_v8() {
    let mut rng = Rng(0x0123_4567_89AB_CDEF);
    // Cased letters, case-ignorable marks and letters that are both, around Σ.
    const PIECES: &[&str] = &[
        "\u{3a3}",
        "\u{3a3}",
        "A",
        "a",
        "1",
        " ",
        "\u{301}",
        "\u{ad}",
        "'",
        ".",
        "\u{2b0}",
        "\u{345}",
        "\u{307}",
        "😀",
        "\u{10400}",
        "\u{1d400}",
        "ǅ",
        "ß",
        "İ",
        "\u{200d}",
    ];
    let strings: Vec<JsString> = (0..5000)
        .map(|_| {
            let len = rng.below(6) + 1;
            JsString::from(
                (0..len)
                    .map(|_| PIECES[rng.below(PIECES.len() as u64) as usize])
                    .collect::<String>(),
            )
        })
        .collect();
    let input: Vec<Json> = strings.iter().map(|s| json!(s.units())).collect();
    let expected = node(
        &format!(
            "{PRELUDE}out(input.map((u) => {{ const s = String.fromCharCode(...u); return [encode(s.toLowerCase()), encode(s.toUpperCase())]; }}));"
        ),
        &json!(input),
    );
    for (s, expected) in strings.iter().zip(expected.as_array().unwrap()) {
        assert_eq!(
            encode(&string_methods::change_case(s, false)),
            expected[0],
            "{s:?}.toLowerCase()"
        );
        assert_eq!(
            encode(&string_methods::change_case(s, true)),
            expected[1],
            "{s:?}.toUpperCase()"
        );
    }
}

#[test]
fn parse_float_and_uri_functions_match_v8() {
    let mut rng = Rng(0x0F0F_0F0F_1234_4321);
    const PIECES: &[&str] = &[
        "1",
        "0",
        "9",
        ".",
        "e",
        "E",
        "+",
        "-",
        " ",
        "\u{a0}",
        "\n",
        "Infinity",
        "x",
        "_",
        "5",
        "%",
        "%41",
        "%C3%A9",
        "%E2%82%AC",
        "%F0%9F%98%80",
        "%ZZ",
        "%C0%80",
        "%ED%A0%80",
        "é",
        "😀",
        "/",
        "?",
        "#",
    ];
    let mut strings: Vec<JsString> = (0..6000)
        .map(|_| {
            let len = rng.below(7);
            JsString::from(
                (0..len)
                    .map(|_| PIECES[rng.below(PIECES.len() as u64) as usize])
                    .collect::<String>(),
            )
        })
        .collect();
    strings.push(JsString::from_units(vec![0x61, 0xD800]));
    strings.push(JsString::from_units(vec![0xDC00]));
    let input: Vec<Json> = strings.iter().map(|s| json!(s.units())).collect();
    let expected = node(
        &format!(
            "{PRELUDE}out(input.map((u) => {{ const s = String.fromCharCode(...u); return [attempt(() => parseFloat(s)), attempt(() => encodeURIComponent(s)), attempt(() => decodeURIComponent(s))]; }}));"
        ),
        &json!(input),
    );
    for (s, expected) in strings.iter().zip(expected.as_array().unwrap()) {
        let value = [Value::String(s.clone())];
        assert_eq!(
            run("parseFloat", None, &value),
            expected[0],
            "parseFloat({s:?})"
        );
        assert_eq!(
            run("encodeURIComponent", None, &value),
            expected[1],
            "encodeURIComponent({s:?})"
        );
        assert_eq!(
            run("decodeURIComponent", None, &value),
            expected[2],
            "decodeURIComponent({s:?})"
        );
    }
    // The number text the rest of the runtime uses agrees with what parseFloat reads.
    assert_eq!(number::to_string(0.1 + 0.2), "0.30000000000000004");
}

#[test]
fn number_statics_match_v8() {
    let values = vec![
        Value::Number(1.0),
        Value::Number(1.5),
        Value::Number(-0.0),
        Value::Number(f64::NAN),
        Value::Number(f64::INFINITY),
        Value::Number(9007199254740991.0),
        Value::Number(9007199254740992.0),
        Value::Number(-9007199254740991.0),
        Value::Number(1e300),
        Value::str("1"),
        Value::str(""),
        Value::Null,
        Value::Undefined,
        Value::Bool(true),
    ];
    let ids = [
        "Number.isFinite",
        "Number.isNaN",
        "Number.isInteger",
        "Number.isSafeInteger",
        "isFinite",
        "Boolean",
        "Array.isArray",
    ];
    let input: Vec<Json> = values.iter().map(encode).collect();
    let expected = node(
        &format!(
            "{PRELUDE}const fns = [Number.isFinite, Number.isNaN, Number.isInteger, Number.isSafeInteger, isFinite, Boolean, Array.isArray]; out(input.map((v) => fns.map((f) => attempt(() => f(decode(v))))));"
        ),
        &json!(input),
    );
    for (value, expected) in values.iter().zip(expected.as_array().unwrap()) {
        for (i, id) in ids.iter().enumerate() {
            assert_eq!(
                run(id, None, std::slice::from_ref(value)),
                expected[i],
                "{id}({value:?})"
            );
        }
    }
}
