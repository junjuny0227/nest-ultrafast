//! The JavaScript semantics in `nest_ultrafast_runtime::js` and the request parsers,
//! checked against a real Node.js process on generated and hand-picked inputs.
//!
//! Needs `node` on PATH and `npm install` at the repository root (for `qs`).

use std::{
    io::Write,
    path::PathBuf,
    process::{Command, Stdio},
};

use nest_ultrafast_runtime::{
    body::{self, Outcome},
    js::{self, JsString, Object, Value, json, number, uri},
    querystring,
};
use serde_json::{Value as Json, json};

/// Runs `script` in Node with `input` on stdin and returns its JSON output.
fn node(script: &str, input: &Json) -> Json {
    let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut child = Command::new("node")
        .arg("-e")
        .arg(script)
        .current_dir(repo)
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

/// Strings cross the process boundary as UTF-16 code unit arrays, so lone surrogates
/// survive.
const PRELUDE: &str = r#"
const input = JSON.parse(require('fs').readFileSync(0, 'utf8'));
const str = (units) => String.fromCharCode(...units);
const units = (s) => Array.from({ length: s.length }, (_, i) => s.charCodeAt(i));
const out = (v) => process.stdout.write(JSON.stringify(v));
"#;

fn units(s: &JsString) -> Json {
    json!(s.units())
}

fn from_units(v: &Json) -> JsString {
    JsString::from_units(
        v.as_array()
            .unwrap()
            .iter()
            .map(|u| u.as_u64().unwrap() as u16)
            .collect(),
    )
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

    fn pick<'a>(&mut self, items: &[&'a str]) -> &'a str {
        items[self.below(items.len() as u64) as usize]
    }
}

#[test]
fn number_to_string_matches_v8() {
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    let mut values: Vec<f64> = vec![
        0.0,
        -0.0,
        1.0,
        0.1,
        0.5,
        1e21,
        1e-7,
        123e-20,
        5e-324,
        1.7976931348623157e308,
        9007199254740993.0,
        0.000001,
        1e20,
        1.5e300,
        -2.5e-5,
        100.0,
        4.35,
        0.3,
    ];
    for _ in 0..3000 {
        values.push(f64::from_bits(rng.next()));
    }
    for _ in 0..1000 {
        let mantissa = rng.below(1_000_000_000) as f64;
        let exponent = rng.below(60) as i32 - 30;
        values.push(mantissa * 10f64.powi(exponent));
    }
    for _ in 0..500 {
        values.push((rng.below(1 << 20) as f64) / (rng.below(1000) as f64 + 1.0));
    }
    let bits: Vec<String> = values
        .iter()
        .map(|v| format!("{:016x}", v.to_bits()))
        .collect();
    let expected = node(
        &format!(
            "{PRELUDE}out(input.map((h) => {{ const b = new DataView(new ArrayBuffer(8)); b.setBigUint64(0, BigInt('0x' + h)); return String(b.getFloat64(0)); }}));"
        ),
        &json!(bits),
    );
    for (value, expected) in values.iter().zip(expected.as_array().unwrap()) {
        assert_eq!(
            number::to_string(*value),
            expected.as_str().unwrap(),
            "{value:e}"
        );
    }
}

#[test]
fn string_to_number_matches_v8() {
    let mut inputs: Vec<String> = [
        "",
        " ",
        "0",
        "-0",
        "+1",
        "1.",
        ".5",
        ".",
        "1e3",
        "1E+3",
        "1e-3",
        "1e",
        "e5",
        "0x1f",
        "0X1F",
        "-0x1",
        "0b101",
        "0o17",
        "0o8",
        "0x",
        "Infinity",
        "-Infinity",
        "+Infinity",
        "infinity",
        "NaN",
        "1_0",
        " \t\n\u{b}\u{c}\r\u{a0}\u{feff}\u{2028}\u{3000}12\u{2029}",
        "\u{85}1",
        "\u{180e}1",
        "12abc",
        "0001",
        "1e400",
        "-1e-400",
        "0x1fffffffffffff",
        "0x20000000000001",
        "0x20000000000003",
        "0x1234567890abcdef1234",
        "0b11111111111111111111111111111111111111111111111111111",
        "9007199254740993",
        "123456789012345678901234567890",
        "1.7976931348623159e308",
        "٣",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    let mut rng = Rng(42);
    let alphabet = ["0", "1", "9", ".", "e", "E", "-", "+", " ", "x", "b", "5"];
    for _ in 0..2000 {
        let len = rng.below(8) as usize;
        inputs.push((0..len).map(|_| rng.pick(&alphabet)).collect());
    }
    let encoded: Vec<Json> = inputs
        .iter()
        .map(|s| units(&JsString::from(s.as_str())))
        .collect();
    let expected = node(
        &format!(
            "{PRELUDE}out(input.map((u) => {{ const n = Number(str(u)); return Number.isNaN(n) ? 'NaN' : Object.is(n, -0) ? '-0' : String(n); }}));"
        ),
        &json!(encoded),
    );
    for (input, expected) in inputs.iter().zip(expected.as_array().unwrap()) {
        let actual = number::from_js_string(&JsString::from(input.as_str()));
        let actual = if actual.is_nan() {
            "NaN".to_owned()
        } else if actual == 0.0 && actual.is_sign_negative() {
            "-0".to_owned()
        } else {
            number::to_string(actual)
        };
        assert_eq!(actual, expected.as_str().unwrap(), "Number({input:?})");
    }
}

fn json_corpus() -> Vec<JsString> {
    let mut corpus: Vec<JsString> = [
        "",
        " ",
        "{",
        "[",
        "{\"a\"",
        "{\"a\":",
        "{\"a\":1",
        "{\"a\":1,",
        "[1",
        "[1,",
        "[1,]",
        "{\"a\":1,}",
        "{,}",
        "{a:1}",
        "{\"a\" 1}",
        "[1 2]",
        "tru",
        "trux",
        "nulL",
        "true false",
        "{}x",
        "{} ",
        "[]]",
        "-",
        "-a",
        "01",
        "1.",
        "1.a",
        "1e",
        "1e+",
        ".5",
        "+1",
        "\"abc",
        "\"a\\",
        "\"a\\x\"",
        "\"a\\u12\"",
        "\"\u{1}\"",
        "\"a\nb\"",
        "undefined",
        "NaN",
        "Infinity",
        "[object Object]",
        "{\"a\": tru}",
        "{\"aaaaaaaaaaaaaaaaaaaaaa\":x}",
        "xaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
        "aaaaaaaaaaaaaaaaaaaa",
        "aaaaaaaaaaaaaaaaaaaaa",
        "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaxaaaaaaaaaaaaaaaaaaaaaaaaaaa",
        "{\n\"a\":\n1,\n}",
        "{\r\n\"a\":1\r\n,}",
        "{\r\"a\":1\r,}",
        "\n\n  x",
        "[t\"]",
        "[t1]",
        "[t-]",
        "[€]",
        "[😀]",
        "{\"k\":😀}",
        "\u{a0}[]",
        "\u{feff}{}",
        "[1]\u{0}",
        "{\"b\":1,\"a\":[true,null,-0.5e3],\"10\":\"ten\",\"b\":2}",
        "{\"__proto__\":{\"x\":1},\"4294967295\":1,\"4294967294\":2,\"1\":3}",
        "[1e400,-0,1E-400,0.1e1]",
        "\"\\ud800\\udc00\\ud800x\\udfff\"",
        "{\"\":\"\",\"\\u0000\":\"\\/\"}",
        "  [\t\r\n1 ]  ",
        "[1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,x]",
    ]
    .iter()
    .map(|s| JsString::from(*s))
    .collect();
    let mut rng = Rng(7);
    let pieces = [
        "{", "}", "[", "]", ",", ":", "\"a\"", "\"", "1", "-", ".", "e", "0", "true", "nul", " ",
        "\n", "\\", "\\u", "x", "\u{1}", "😀",
    ];
    for _ in 0..3000 {
        let len = rng.below(10) as usize + 1;
        let text: String = (0..len).map(|_| rng.pick(&pieces)).collect();
        corpus.push(JsString::from(text.as_str()));
    }
    corpus
}

#[test]
fn json_parse_matches_v8_including_error_messages() {
    let corpus = json_corpus();
    let expected = node(
        &format!(
            "{PRELUDE}out(input.map((u) => {{ try {{ return {{ ok: units(JSON.stringify(JSON.parse(str(u)))) }}; }} catch (e) {{ return {{ err: units(e.message) }}; }} }}));"
        ),
        &json!(corpus.iter().map(units).collect::<Vec<_>>()),
    );
    for (input, expected) in corpus.iter().zip(expected.as_array().unwrap()) {
        let actual = match json::parse(input) {
            Ok(value) => json!({ "ok": units(&json::stringify(&value).unwrap().unwrap()) }),
            Err(message) => json!({ "err": units(&message) }),
        };
        assert_eq!(
            describe(&actual),
            describe(expected),
            "JSON.parse({input:?})"
        );
    }
}

fn describe(result: &Json) -> String {
    let (kind, value) = result.as_object().unwrap().iter().next().unwrap();
    format!("{kind}: {}", from_units(value))
}

#[test]
fn json_stringify_matches_v8() {
    // Every BMP code unit class that JSON.stringify treats specially, plus surrogates.
    let mut strings: Vec<JsString> = (0u16..0x80)
        .map(|u| JsString::from_units(vec![u, 0x61]))
        .collect();
    strings.push(JsString::from_units(vec![0xD800]));
    strings.push(JsString::from_units(vec![0xDC00, 0xD800]));
    strings.push(JsString::from_units(vec![0xD83D, 0xDE00]));
    strings.push(JsString::from("\u{2028}\u{2029}\u{7f}é"));
    let values = Value::array(strings.iter().cloned().map(Value::String).collect());
    let expected = node(
        &format!("{PRELUDE}out(units(JSON.stringify(input.map(str))));"),
        &json!(strings.iter().map(units).collect::<Vec<_>>()),
    );
    assert_eq!(units(&json::stringify(&values).unwrap().unwrap()), expected);
}

#[test]
fn object_key_order_matches_v8() {
    let mut rng = Rng(99);
    let keys = [
        "a",
        "b",
        "0",
        "1",
        "10",
        "2",
        "01",
        "-1",
        "1.5",
        "4294967294",
        "4294967295",
        "z",
        "",
    ];
    let mut cases: Vec<Vec<String>> = Vec::new();
    for _ in 0..300 {
        let len = rng.below(8) as usize;
        cases.push((0..len).map(|_| rng.pick(&keys).to_owned()).collect());
    }
    let expected = node(
        &format!(
            "{PRELUDE}out(input.map((ks) => {{ const o = {{}}; ks.forEach((k, i) => {{ o[k] = i; }}); return JSON.stringify(o); }}));"
        ),
        &json!(cases),
    );
    for (keys, expected) in cases.iter().zip(expected.as_array().unwrap()) {
        let mut object = js::Object::new();
        for (i, key) in keys.iter().enumerate() {
            object.set(JsString::from(key.as_str()), Value::Number(i as f64));
        }
        let actual = json::stringify(&Value::from_object(object))
            .unwrap()
            .unwrap();
        assert_eq!(
            actual.to_string_lossy(),
            expected.as_str().unwrap(),
            "{keys:?}"
        );
    }
}

#[test]
fn string_conversion_and_plus_match_v8() {
    // [a, b] pairs over a small universe of values, built the same way on both sides.
    let universe = r#"[undefined, null, true, false, 0, -0, 1.5, NaN, 1e21, "", "1", "a", [], [1, [2, null], undefined], {}, {"x": 1}]"#;
    let rust_universe = || {
        vec![
            Value::Undefined,
            Value::Null,
            Value::Bool(true),
            Value::Bool(false),
            Value::Number(0.0),
            Value::Number(-0.0),
            Value::Number(1.5),
            Value::Number(f64::NAN),
            Value::Number(1e21),
            Value::str(""),
            Value::str("1"),
            Value::str("a"),
            Value::array(vec![]),
            Value::array(vec![
                Value::Number(1.0),
                Value::array(vec![Value::Number(2.0), Value::Null]),
                Value::Undefined,
            ]),
            Value::object(vec![]),
            Value::object(vec![("x", Value::Number(1.0))]),
        ]
    };
    let expected = node(
        &format!(
            "{PRELUDE}const u = {universe}; const r = []; for (const a of u) for (const b of u) {{ const s = a + b; r.push([String(a), typeof s === 'number' ? (Object.is(s, -0) ? '-0' : String(s)) : 'str:' + s, a === b, !a, -a]); }} out(r.map((x) => x.map(String)));"
        ),
        &json!(null),
    );
    let values = rust_universe();
    let mut expected = expected.as_array().unwrap().iter();
    for a in &values {
        for b in &values {
            let row = expected.next().unwrap();
            let sum = js::add(a, b).unwrap();
            let sum = match &sum {
                Value::Number(n) if *n == 0.0 && n.is_sign_negative() => "-0".to_owned(),
                Value::Number(n) => number::to_string(*n),
                other => format!("str:{}", other.to_js_string().unwrap()),
            };
            let actual = json!([
                a.to_js_string().unwrap().to_string_lossy(),
                sum,
                js::strict_equals(a, b).to_string(),
                (!a.truthy()).to_string(),
                js::negate(a)
                    .unwrap()
                    .to_js_string()
                    .unwrap()
                    .to_string_lossy(),
            ]);
            assert_eq!(&actual, row, "{a:?} + {b:?}");
        }
    }
}

/// `String(n)` with `-0` told apart.
fn number_text(value: &Value) -> String {
    match value {
        Value::Number(n) if *n == 0.0 && n.is_sign_negative() => "-0".to_owned(),
        other => other.to_js_string().unwrap().to_string_lossy(),
    }
}

#[test]
fn arithmetic_comparison_and_spread_match_v8() {
    let universe = r#"[undefined, null, true, false, 0, -0, 1.5, -7, 3, NaN, Infinity, -Infinity, 1e21, "", "1", "10", "9", "a", "ab", "B", [], [2], [1, 2], {}, {"x": 1, "2": 0}]"#;
    let values = vec![
        Value::Undefined,
        Value::Null,
        Value::Bool(true),
        Value::Bool(false),
        Value::Number(0.0),
        Value::Number(-0.0),
        Value::Number(1.5),
        Value::Number(-7.0),
        Value::Number(3.0),
        Value::Number(f64::NAN),
        Value::Number(f64::INFINITY),
        Value::Number(f64::NEG_INFINITY),
        Value::Number(1e21),
        Value::str(""),
        Value::str("1"),
        Value::str("10"),
        Value::str("9"),
        Value::str("a"),
        Value::str("ab"),
        Value::str("B"),
        Value::array(vec![]),
        Value::array(vec![Value::Number(2.0)]),
        Value::array(vec![Value::Number(1.0), Value::Number(2.0)]),
        Value::object(vec![]),
        Value::object(vec![("x", Value::Number(1.0)), ("2", Value::Number(0.0))]),
    ];
    let expected = node(
        &format!(
            "{PRELUDE}const u = {universe}; const n = (v) => Object.is(v, -0) ? '-0' : String(v); const r = []; \
             for (const a of u) {{ let x = a; const post = x++; let y = a; --y; \
             r.push(['spread', JSON.stringify({{ k: 1, ...a }}), n(post), n(x), n(y)]); \
             for (const b of u) r.push([n(a - b), n(a * b), n(a / b), n(a % b), a < b, a > b, a <= b, a >= b].map(String)); }} out(r);"
        ),
        &json!(null),
    );
    let mut expected = expected.as_array().unwrap().iter();
    for a in &values {
        let mut spread = Object::new();
        js::put(&mut spread, "k", Value::Number(1.0));
        js::spread_into(&mut spread, a);
        let (post, x) = js::update(a, 1.0).unwrap();
        let (_, y) = js::update(a, -1.0).unwrap();
        let actual = json!([
            "spread",
            json::stringify(&Value::from_object(spread))
                .unwrap()
                .unwrap()
                .to_string_lossy(),
            number_text(&post),
            number_text(&x),
            number_text(&y),
        ]);
        assert_eq!(&actual, expected.next().unwrap(), "{a:?}");
        for b in &values {
            let actual = json!([
                number_text(&js::subtract(a, b).unwrap()),
                number_text(&js::multiply(a, b).unwrap()),
                number_text(&js::divide(a, b).unwrap()),
                number_text(&js::remainder(a, b).unwrap()),
                number_text(&js::lt(a, b).unwrap()),
                number_text(&js::gt(a, b).unwrap()),
                number_text(&js::le(a, b).unwrap()),
                number_text(&js::ge(a, b).unwrap()),
            ]);
            assert_eq!(&actual, expected.next().unwrap(), "{a:?} op {b:?}");
        }
    }
}

#[test]
fn array_methods_and_assignment_errors_match_v8() {
    // The callbacks push while iterating and read the array's later elements: `find`,
    // `filter` and `map` visit the original length only and see earlier writes.
    let expected = node(
        &format!(
            "{PRELUDE}const a = [1, 2, 3]; const seen = []; \
             const found = a.find((x, i, arr) => {{ seen.push(x, i, arr.length); if (i === 0) {{ arr.push(9); arr[1] = 20; }} return x > 15; }}); \
             const filtered = a.filter((x) => x !== 3); const mapped = a.map((x, i) => x + i); const idx = a.findIndex((x) => x === 9); \
             const errors = []; for (const [t, k] of [[undefined, 'p'], [null, 'q'], ['s', 'r'], [1, 's'], [true, 't']]) {{ try {{ 'use strict'; (function () {{ 'use strict'; t[k] = 1; }})(); }} catch (e) {{ errors.push(e.message); }} }} \
             out([found, seen, filtered, mapped, idx, a.push(7, 8), a, errors]);"
        ),
        &json!(null),
    );
    let a = Value::array(vec![
        Value::Number(1.0),
        Value::Number(2.0),
        Value::Number(3.0),
    ]);
    let seen = Value::array(vec![]);
    let found = js::find::<js::TypeError>(&a, "a.find", |x, i, arr| {
        js::push(
            &seen,
            "seen.push",
            vec![
                x.clone(),
                i.clone(),
                arr.get(&js::JsString::from("length"))?,
            ],
        )?;
        if js::strict_equals(&i, &Value::Number(0.0)) {
            js::push(&arr, "arr.push", vec![Value::Number(9.0)])?;
            js::set(&arr, "1", Value::Number(20.0)).unwrap();
        }
        js::gt(&x, &Value::Number(15.0))
    })
    .unwrap();
    let filtered = js::filter::<js::TypeError>(&a, "a.filter", |x, _, _| {
        Ok(Value::Bool(!js::strict_equals(&x, &Value::Number(3.0))))
    })
    .unwrap();
    let mapped = js::map::<js::TypeError>(&a, "a.map", |x, i, _| js::add(&x, &i)).unwrap();
    let idx = js::find_index::<js::TypeError>(&a, "a.findIndex", |x, _, _| {
        Ok(Value::Bool(js::strict_equals(&x, &Value::Number(9.0))))
    })
    .unwrap();
    let pushed = js::push(&a, "a.push", vec![Value::Number(7.0), Value::Number(8.0)]).unwrap();
    let errors: Vec<Value> = [
        (Value::Undefined, "p"),
        (Value::Null, "q"),
        (Value::str("s"), "r"),
        (Value::Number(1.0), "s"),
        (Value::Bool(true), "t"),
    ]
    .into_iter()
    .map(
        |(target, key)| match js::set(&target, key, Value::Number(1.0)) {
            Err(nest_ultrafast_runtime::Thrown::Error(message)) => {
                Value::str(message.text().strip_prefix("TypeError: ").unwrap())
            }
            other => panic!("{other:?}"),
        },
    )
    .collect();
    let actual = Value::array(vec![
        found,
        seen,
        filtered,
        mapped,
        idx,
        pushed,
        a.clone(),
        Value::array(errors),
    ]);
    let actual: Json =
        serde_json::from_str(&json::stringify(&actual).unwrap().unwrap().to_string_lossy())
            .unwrap();
    assert_eq!(actual, expected);
    assert_eq!(
        js::map::<js::TypeError>(&Value::Undefined, "this.cats.map", |x, _, _| Ok(x))
            .unwrap_err()
            .0,
        "Cannot read properties of undefined (reading 'map')"
    );
    assert_eq!(
        js::push(&Value::str("x"), "name.push", vec![])
            .unwrap_err()
            .0,
        "name.push is not a function"
    );
}

fn query_corpus() -> Vec<String> {
    let mut corpus: Vec<String> = [
        "",
        "a",
        "a=",
        "=a",
        "&",
        "&&a=1&&",
        "a=1&a=2&a=3",
        "a=1&b=2&a=3",
        "z=1&10=x&2=y",
        "q=a+b",
        "%E0%A4%A",
        "a=%E0%A4%A",
        "a=%zz%41",
        "a=100%",
        "%6Bey=v",
        "a%3Db=c",
        "a=b=c",
        "+=+",
        "a+b=c+d",
        "%2",
        "a=%2",
        "a=%%41",
        "a=%C3%A9%F0%9F%A6%80",
        "a=%ED%A0%80",
        "toString=1&__proto__=2&constructor=3",
        "a[b]=1&a[]=2",
        "a=1&a[]=2",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    let mut rng = Rng(1234);
    let pieces = [
        "a", "b", "1", "=", "&", "+", "%", "%4", "%41", "%E0", "%A4", "%zz", "%C3%A9", "[", "]",
        "%5B",
    ];
    for _ in 0..2000 {
        let len = rng.below(9) as usize;
        corpus.push((0..len).map(|_| rng.pick(&pieces)).collect());
    }
    corpus
}

#[test]
fn querystring_parse_matches_node() {
    let corpus = query_corpus();
    let expected = node(
        &format!(
            "{PRELUDE}const qs = require('querystring'); out(input.map((s) => units(JSON.stringify(qs.parse(s)))));"
        ),
        &json!(corpus),
    );
    for (input, expected) in corpus.iter().zip(expected.as_array().unwrap()) {
        let parsed = Value::from_object(querystring::parse(&JsString::from(input.as_str())));
        assert_eq!(
            units(&json::stringify(&parsed).unwrap().unwrap()),
            *expected,
            "querystring.parse({input:?}): {}",
            from_units(expected)
        );
    }
}

#[test]
fn decode_uri_component_matches_v8() {
    let mut corpus: Vec<String> = Vec::new();
    let mut rng = Rng(555);
    let bytes = [
        "%41", "%C3", "%A9", "%E0", "%A4", "%80", "%BF", "%F0", "%9F", "%ED", "%A0", "%C0", "%F4",
        "%90", "%FF", "%", "%4", "a", "+",
    ];
    for _ in 0..3000 {
        let len = rng.below(6) as usize;
        corpus.push((0..len).map(|_| rng.pick(&bytes)).collect());
    }
    let expected = node(
        &format!(
            "{PRELUDE}out(input.map((s) => {{ try {{ return units(decodeURIComponent(s)); }} catch {{ return null; }} }}));"
        ),
        &json!(corpus),
    );
    for (input, expected) in corpus.iter().zip(expected.as_array().unwrap()) {
        let actual = uri::decode_uri_component(&JsString::from(input.as_str())).map(|s| units(&s));
        assert_eq!(
            actual.unwrap_or(Json::Null),
            *expected,
            "decodeURIComponent({input:?})"
        );
    }
}

#[test]
fn urlencoded_bodies_match_body_parser() {
    // body-parser 2's extended parser, as Nest configures it; bracket keys are out of
    // scope (nest-ultrafast answers them with a logged 500).
    let corpus: Vec<String> = query_corpus()
        .into_iter()
        .filter(|s| !s.contains('[') && !s.to_ascii_lowercase().contains("%5b"))
        .collect();
    // `extended: false` (body-parser 2.4: qs with depth 0 and `arrayLimit` the
    // parameter count) reads keys without brackets the same way.
    for extended in [true, false] {
        let options = if extended {
            "arrayLimit: Math.max(100, count), depth: 32"
        } else {
            "arrayLimit: count, depth: 0"
        };
        let expected = node(
            &format!(
                "{PRELUDE}const qs = require('qs'); out(input.map((s) => {{ if (!s.length) return units('{{}}'); const count = s.split('&').length; return units(JSON.stringify(qs.parse(s, {{ allowPrototypes: true, {options}, parameterLimit: 1000, strictDepth: true }}))); }}));"
            ),
            &json!(corpus),
        );
        let parser = body::Parser::with_options(
            body::Kind::Urlencoded,
            &Value::object(vec![("extended", Value::Bool(extended))]),
            false,
        )
        .unwrap();
        for (input, expected) in corpus.iter().zip(expected.as_array().unwrap()) {
            let request = nest_ultrafast_runtime::express::RequestHead {
                method: "POST".to_owned(),
                original_url: "/".to_owned(),
                headers: vec![
                    (
                        "content-type".to_owned(),
                        JsString::from("application/x-www-form-urlencoded"),
                    ),
                    (
                        "content-length".to_owned(),
                        JsString::from(input.len().to_string().as_str()),
                    ),
                ],
                remote_address: None,
                absolute: None,
            };
            let actual = match parser.run(&request, input.as_bytes()) {
                Outcome::Parsed { body, .. } => units(&json::stringify(&body).unwrap().unwrap()),
                Outcome::Skipped => panic!("{input:?}: skipped"),
                Outcome::Failed(thrown) => panic!("{input:?}: {}", thrown.describe()),
            };
            assert_eq!(
                actual,
                *expected,
                "qs.parse({input:?}) (extended: {extended}): {}",
                from_units(expected)
            );
        }
    }
}

/// A value described in JSON, built the same way on both sides: numbers as their
/// `String()` text, strings as UTF-16 units, `{"o": [[k, v]...]}` objects,
/// `{"np": [...]}` null-prototype objects, `{"self": [...]}` an array that ends with
/// itself, `{"u": 0}` undefined.
fn build(description: &Json) -> Value {
    match description {
        Json::Null => Value::Null,
        Json::Bool(b) => Value::Bool(*b),
        Json::Array(items) => Value::array(items.iter().map(build).collect()),
        Json::Object(map) => {
            let (kind, inner) = map.iter().next().unwrap();
            match kind.as_str() {
                "n" => Value::Number(number::from_js_string(&JsString::from(
                    inner.as_str().unwrap(),
                ))),
                "s" => Value::String(from_units(inner)),
                "u" => Value::Undefined,
                "self" => {
                    let list = Value::array(inner.as_array().unwrap().iter().map(build).collect());
                    js::push(&list, "list.push", vec![list.clone()]).unwrap();
                    list
                }
                "o" | "np" => {
                    let mut object = if kind == "np" {
                        Object::with_null_prototype()
                    } else {
                        Object::new()
                    };
                    for entry in inner.as_array().unwrap() {
                        js::put(
                            &mut object,
                            &from_units(&entry[0]).to_string_lossy(),
                            build(&entry[1]),
                        );
                    }
                    Value::from_object(object)
                }
                other => panic!("unknown description {other}"),
            }
        }
        Json::Number(_) | Json::String(_) => panic!("numbers and strings are described"),
    }
}

fn s(text: &str) -> Json {
    json!({ "s": text.encode_utf16().collect::<Vec<u16>>() })
}

fn n(text: &str) -> Json {
    json!({ "n": text })
}

fn o(entries: &[(&str, Json)]) -> Json {
    json!({ "o": entries.iter().map(|(k, v)| json!([k.encode_utf16().collect::<Vec<u16>>(), v])).collect::<Vec<_>>() })
}

fn random_value(rng: &mut Rng, depth: u32) -> Json {
    let strings = [
        "",
        "a",
        "Tom",
        "it's",
        "say \"hi\"",
        "both ' and \"",
        "all ' \" `",
        "line\nbreak",
        "tab\there",
        "back\\slash",
        "caf\u{e9}",
        "\u{1F980}",
        "\u{4E2D}\u{6587}",
        "\u{7f}\u{85}",
        "a fairly long string that keeps going and going past the line width of eighty",
        "multi\nline\nstring that is long enough to be split by inspect at the newline chars ok",
        "$x",
        "1",
        "key-with-dash",
        "_ok9",
    ];
    let numbers = [
        "0",
        "-0",
        "1",
        "-1.5",
        "3.14",
        "1e+21",
        "1e-7",
        "NaN",
        "Infinity",
        "-Infinity",
        "42",
        "123456",
    ];
    match rng.below(if depth > 3 { 6 } else { 9 }) {
        0 => s(rng.pick(&strings)),
        1 | 2 => n(rng.pick(&numbers)),
        3 => json!(rng.below(2) == 0),
        4 => Json::Null,
        5 => json!({ "u": 0 }),
        6 => {
            let len = match rng.below(4) {
                0 => rng.below(4),
                1 => 7 + rng.below(30),
                2 => 101 + rng.below(5),
                _ => rng.below(10),
            };
            let numeric = rng.below(2) == 0;
            Json::Array(
                (0..len)
                    .map(|_| {
                        if numeric {
                            n(rng.pick(&numbers))
                        } else {
                            random_value(rng, depth + 1)
                        }
                    })
                    .collect(),
            )
        }
        7 => {
            let len = rng.below(7);
            let entries: Vec<(&str, Json)> = (0..len)
                .map(|_| (rng.pick(&strings), random_value(rng, depth + 1)))
                .collect();
            let mut object = o(&entries);
            if rng.below(5) == 0 {
                object = json!({ "np": object["o"] });
            }
            object
        }
        _ => json!({ "self": [random_value(rng, depth + 1)] }),
    }
}

#[test]
fn console_log_formatting_matches_node() {
    let mut cases: Vec<Json> = vec![
        json!([o(&[
            ("id", n("1")),
            ("name", s("Tom")),
            ("tags", json!([s("a"), s("b")]))
        ])]),
        json!([
            s("cat"),
            o(&[("a", o(&[("b", o(&[("c", o(&[("d", n("1"))]))]))]))])
        ]),
        json!([
            s("%s is %d years, %i%% sure, %f, %j %o %O %c|"),
            s("Tom"),
            s("4.5"),
            n("99.9"),
            s("2.5e3x"),
            o(&[("a", n("1"))]),
            json!([n("1")]),
            o(&[]),
            s("color: red")
        ]),
        json!([
            s("%s %s %s %s"),
            json!([n("1"), json!([n("2"), json!([n("3")])])]),
            o(&[("x", o(&[]))]),
            n("-0"),
            json!({"u": 0})
        ]),
        json!([s("%d %i %f"), json!([n("7")]), s("  0x1F"), s(" -.5e1z")]),
        json!([s("no args %s")]),
        json!([s("100%"), n("1")]),
        json!([s("%j"), json!({ "self": [] })]),
        json!([json!({ "np": [] }), o(&[]), json!([])]),
        json!([(0..26).map(|i| n(&i.to_string())).collect::<Vec<_>>()]),
        json!([(0..130)
            .map(|i| n(&(i * 7).to_string()))
            .collect::<Vec<_>>()]),
        json!([(0..12).map(|i| s(&"x".repeat(i))).collect::<Vec<_>>()]),
        json!([n("1"), s("two"), json!(true), Json::Null, json!({"u": 0})]),
    ];
    let mut rng = Rng(0xC0FF_EE00_1234_5678);
    for _ in 0..600 {
        let count = 1 + rng.below(3);
        let mut args: Vec<Json> = (0..count).map(|_| random_value(&mut rng, 0)).collect();
        if rng.below(4) == 0 {
            args.insert(
                0,
                s(rng.pick(&["%s and %s", "%d|%i|%f", "%j %O", "%o", "x %% %s %c"])),
            );
        }
        cases.push(Json::Array(args));
    }
    let expected = node(
        &format!(
            "{PRELUDE}const util = require('util');
const build = (d) => {{
  if (d === null || typeof d === 'boolean') return d;
  if (Array.isArray(d)) return d.map(build);
  if ('n' in d) return Number(d.n);
  if ('s' in d) return str(d.s);
  if ('u' in d) return undefined;
  if ('self' in d) {{ const a = d.self.map(build); a.push(a); return a; }}
  const o = 'np' in d ? Object.create(null) : {{}};
  for (const [k, v] of d.o ?? d.np) o[str(k)] = build(v);
  return o;
}};
out(input.map((args) => {{ try {{ return units(util.formatWithOptions({{}}, ...args.map(build))); }} catch (e) {{ return e.name; }} }}));"
        ),
        &json!(cases),
    );
    for (case, expected) in cases.iter().zip(expected.as_array().unwrap()) {
        let args: Vec<Value> = case.as_array().unwrap().iter().map(build).collect();
        // `%d` and `%i` of an object without a prototype throw, as in Node.
        let Ok(actual) = js::inspect::format(&args) else {
            assert_eq!(expected, "TypeError", "util.format({case})");
            continue;
        };
        let (node, ours) = (
            from_units(expected).to_string_lossy(),
            actual.to_string_lossy(),
        );
        if node != ours {
            // The first line that differs, with its neighbours.
            let (node_lines, our_lines): (Vec<&str>, Vec<&str>) =
                (node.lines().collect(), ours.lines().collect());
            let at = (0..node_lines.len().max(our_lines.len()))
                .find(|&i| node_lines.get(i) != our_lines.get(i))
                .unwrap_or(0);
            let window =
                |lines: &[&str]| lines[at.saturating_sub(2)..(at + 3).min(lines.len())].join("\n");
            panic!(
                "util.format differs at line {at}\n-- node:\n{}\n-- ours:\n{}",
                window(&node_lines),
                window(&our_lines)
            );
        }
    }
}

/// `object.name` where `name` is a property of a built-in prototype other than
/// `Object.prototype` (`payload.sub`): `js::get_checked` answers what V8 answers, or a
/// refusal exactly where V8 answers the inherited function.
#[test]
fn checked_reads_of_prototype_names() {
    const NAMES: [&str; 10] = [
        "sub", "big", "link", "anchor", "at", "flat", "includes", "then", "toFixed", "role",
    ];
    let expected = node(
        &format!(
            r#"{PRELUDE}
const prototypes = [['string', String.prototype], ['array', Array.prototype], ['number', Number.prototype], ['boolean', Boolean.prototype], ['promise', Promise.prototype]];
const own = Object.fromEntries(input.map((name) => [name, `own-${{name}}`]));
const values = [own, {{}}, Object.create(null), 'text', [], 1.5, true, Promise.resolve(1)];
out(input.map((name) => ({{
  prototypes: prototypes.filter(([, p]) => Object.hasOwn(p, name)).map(([kind]) => kind),
  reads: values.map((value) => {{
    const read = value[name];
    return typeof read === 'function' ? 'function' : read === undefined ? null : read;
  }}),
}})));
"#
        ),
        &json!(NAMES),
    );
    let own = Value::object(
        NAMES
            .iter()
            .map(|name| {
                (
                    *name,
                    Value::String(JsString::from(format!("own-{name}").as_str())),
                )
            })
            .collect(),
    );
    let values = [
        own,
        Value::object(vec![]),
        Value::from_object(Object::with_null_prototype()),
        Value::String(JsString::from("text")),
        Value::array(vec![]),
        Value::Number(1.5),
        Value::Bool(true),
        js::promise_resolve(Value::Number(1.0)),
    ];
    for (name, expected) in NAMES.iter().zip(expected.as_array().unwrap()) {
        let prototypes: Vec<js::Prototype> = expected["prototypes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|kind| match kind.as_str().unwrap() {
                "string" => js::Prototype::String,
                "array" => js::Prototype::Array,
                "number" => js::Prototype::Number,
                "boolean" => js::Prototype::Boolean,
                "promise" => js::Prototype::Promise,
                other => panic!("prototype {other}"),
            })
            .collect();
        for (i, (value, read)) in values
            .iter()
            .zip(expected["reads"].as_array().unwrap())
            .enumerate()
        {
            let ours = js::get_checked(value, name, &prototypes);
            match (read.as_str(), ours) {
                (
                    Some("function"),
                    Err(nest_ultrafast_runtime::exception::Thrown::Unsupported(_)),
                ) => {}
                (Some(text), Ok(Value::String(s))) if s.to_string_lossy() == text => {}
                (None, Ok(Value::Undefined)) if read.is_null() => {}
                (_, ours) => panic!("value {i}.{name}: node {read}, ours {ours:?}"),
            }
        }
    }
}
