//! `Date` (M12 slice 2) checked against a real Node.js process on generated inputs:
//! `Date.parse` (V8's ES5 ISO parser, the IMF-fixdate form, and nothing else), `new
//! Date(y, m, ...)` / `Date.UTC` (V8's `MakeDay`/`MakeTime` integer rules), every getter
//! and format, every setter, and the time zone rule (local time exact in UTC, refused in
//! any other zone, never computed wrong).
//!
//! Needs `node` on PATH. Node runs with `TZ=UTC` unless a test says otherwise.

use std::{
    io::Write,
    process::{Command, Stdio},
    sync::Mutex,
};

use nest_ultrafast_runtime::{
    env,
    exception::Thrown,
    js::{Prototype, Value, builtins, date},
};
use serde_json::{Value as Json, json};

/// The tests set `TZ` in the runtime's one `process.env` view: one at a time.
static ZONE: Mutex<()> = Mutex::new(());

fn node(script: &str, input: &Json, zone: &str) -> Json {
    let mut child = Command::new("node")
        .env("TZ", zone)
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

/// Numbers cross as their bits (`-0` survives), strings as they are.
const PRELUDE: &str = r#"
const input = JSON.parse(require('fs').readFileSync(0, 'utf8'));
const bits = (n) => { if (Number.isNaN(n)) return 'NaN'; const b = new DataView(new ArrayBuffer(8)); b.setFloat64(0, n); return b.getBigUint64(0).toString(16).padStart(16, '0'); };
const fromBits = (h) => { if (h === 'NaN') return NaN; const b = new DataView(new ArrayBuffer(8)); b.setBigUint64(0, BigInt('0x' + h)); return b.getFloat64(0); };
const arg = (v) => typeof v === 'object' && v !== null && 'n' in v ? fromBits(v.n) : v;
const enc = (v) => typeof v === 'number' ? { n: bits(v) } : v;
const attempt = (f) => { try { return enc(f()); } catch (e) { return { e: `${e.name}: ${e.message}` }; } };
const out = (v) => process.stdout.write(JSON.stringify(v));
"#;

fn bits(n: f64) -> Json {
    json!({ "n": if n.is_nan() { "NaN".to_owned() } else { format!("{:016x}", n.to_bits()) } })
}

fn value_of(arg: &Json) -> Value {
    match arg {
        Json::Null => Value::Null,
        Json::Bool(b) => Value::Bool(*b),
        Json::String(s) => Value::str(s),
        Json::Object(o) => {
            let h = o["n"].as_str().unwrap();
            Value::Number(if h == "NaN" {
                f64::NAN
            } else {
                f64::from_bits(u64::from_str_radix(h, 16).unwrap())
            })
        }
        other => panic!("{other}"),
    }
}

/// A result as Node's side encodes it, `None` for a refusal.
fn encode(result: Result<Value, Thrown>) -> Option<Json> {
    match result {
        Ok(Value::Number(n)) => Some(bits(n)),
        Ok(Value::String(s)) => Some(json!(s.to_string_lossy())),
        Ok(Value::Null) => Some(Json::Null),
        Ok(other) => panic!("unexpected {other:?}"),
        Err(Thrown::Error(error)) => Some(json!({ "e": error.text() })),
        Err(Thrown::Unsupported(_)) => None,
        Err(other) => panic!("unexpected {other:?}"),
    }
}

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    fn range(&mut self, lo: i64, hi: i64) -> i64 {
        lo + (self.next() % (hi - lo + 1) as u64) as i64
    }
    fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len())]
    }
    /// `pick` for string literals, so `String += ...` needs no deref coercion of `&&str`
    /// (rustc 1.88, the crate's `rust-version` when this was written, does not infer it).
    fn pick_str(&mut self, items: &[&'static str]) -> &'static str {
        items[self.below(items.len())]
    }
}

/// `min` to `max` random digits.
fn digits(rng: &mut Rng, min: usize, max: usize) -> String {
    let count = min + rng.below(max - min + 1);
    (0..count)
        .map(|_| char::from(b'0' + rng.below(10) as u8))
        .collect()
}

/// A string near V8's ES5 date-time form, or near IMF-fixdate.
fn date_string(rng: &mut Rng) -> String {
    let mut s = String::new();
    if rng.below(5) == 0 {
        // IMF-fixdate and its neighbours.
        if rng.below(2) == 0 {
            s += rng.pick_str(&["Sat, ", "sun, ", "Thursday, ", "Xyz, ", ""]);
        }
        s += &format!("{} ", digits(rng, 1, 2));
        s += rng.pick_str(&["Jan", "feb", "DEC", "Sept", "Foo"]);
        s += &format!(" {} ", digits(rng, 4, 4));
        s += &format!("{}:{}", digits(rng, 2, 2), digits(rng, 2, 2));
        if rng.below(2) == 0 {
            s += &format!(":{}", digits(rng, 2, 2));
        }
        s += rng.pick_str(&[" GMT", " utc", " UT", " Z", " EST", ""]);
        return s;
    }
    match rng.below(8) {
        0 => s += &format!("{}{}", rng.pick(&["+", "-"]), digits(rng, 6, 6)),
        1 => s += &digits(rng, 0, 6),
        _ => s += &format!("{}", rng.range(1900, 2100)),
    }
    let field = |rng: &mut Rng, s: &mut String| {
        *s += &match rng.below(10) {
            0 => digits(rng, 1, 3),
            1 => format!("{:02}", rng.range(0, 99)),
            _ => format!("{:02}", rng.range(0, 31)),
        };
    };
    if rng.below(6) != 0 {
        s += "-";
        field(rng, &mut s);
        if rng.below(5) != 0 {
            s += "-";
            field(rng, &mut s);
        }
    }
    if rng.below(5) == 0 {
        return s;
    }
    s += rng.pick_str(&["T", "T", "T", "t", " ", "Tx"]);
    s += &format!("{:02}", rng.range(0, 25));
    if rng.below(12) != 0 {
        s += ":";
        field(rng, &mut s);
    }
    if rng.below(3) != 0 {
        s += ":";
        field(rng, &mut s);
        if rng.below(2) == 0 {
            s += ".";
            s += &digits(rng, 0, 12);
        }
    }
    s += rng.pick_str(&[
        "", "Z", "z", "+", "-", "+09:00", "-09:30", "+0530", "+24:00", "+23:59", "+9", "Z ", "ZZ",
    ]);
    if rng.below(4) == 0 {
        s += &format!("{:02}:{:02}", rng.range(0, 25), rng.range(0, 61));
    }
    s
}

#[test]
fn date_parse_matches_v8_or_refuses() {
    let _zone = ZONE.lock().unwrap_or_else(|e| e.into_inner());
    env::set("TZ", "UTC");
    let mut rng = Rng(0x2026_1216);
    let strings: Vec<String> = (0..20_000).map(|_| date_string(&mut rng)).collect();
    let expected = node(
        "out(input.map((s) => enc(Date.parse(s))));",
        &json!(strings),
        "UTC",
    );
    let (mut exact, mut refused) = (0, 0);
    let mut differ = Vec::new();
    for (s, node) in strings.iter().zip(expected.as_array().unwrap()) {
        match date::parse_value(s) {
            Ok(time) => {
                exact += 1;
                if bits(time) != *node {
                    differ.push(format!("{s:?}: {time} vs {node}"));
                }
            }
            Err(Thrown::Unsupported(_)) => refused += 1,
            Err(other) => panic!("{other:?}"),
        }
    }
    assert!(
        differ.is_empty(),
        "{} differ: {:?}",
        differ.len(),
        &differ[..differ.len().min(20)]
    );
    // A fifth of the generated strings are read (ES5 forms, valid or not, and
    // IMF-fixdate); the rest are V8's legacy forms, refused.
    assert!(exact > 3_000, "exact {exact}, refused {refused}");
}

/// Numbers for the parts of a date and for setters: small, large, fractional, signed.
fn part(rng: &mut Rng) -> Json {
    match rng.below(10) {
        0 => bits(*rng.pick(&[
            0.0,
            -0.0,
            0.5,
            -0.5,
            99.9,
            100.0,
            1e8,
            1e8 + 1.0,
            1e9,
            -1e9,
            8.64e15,
            f64::NAN,
            f64::INFINITY,
            1e6,
            1e6 + 1.0,
            1e7,
            1e7 + 1.0,
            -1e7 - 1.0,
        ])),
        1 => json!(rng.pick(&["7", "x", "", " 12 "])),
        2 => json!(rng.pick(&[Json::Null, json!(true), json!(false)])),
        3 => bits(rng.range(-300_000, 300_000) as f64),
        4 => bits(rng.range(-2_000_000, 2_000_000) as f64 / 7.0),
        _ => bits(rng.range(-100, 2100) as f64),
    }
}

#[test]
fn constructor_and_date_utc_match_v8() {
    let _zone = ZONE.lock().unwrap_or_else(|e| e.into_inner());
    env::set("TZ", "UTC");
    let mut rng = Rng(0x5eed_da7e);
    let calls: Vec<Vec<Json>> = (0..6_000)
        .map(|_| {
            let n = rng.below(8);
            (0..n).map(|_| part(&mut rng)).collect()
        })
        .collect();
    let expected = node(
        "out(input.map((a) => { const v = a.map(arg); return [a.length === 0 ? null : enc(new Date(...v).getTime()), attempt(() => Date.UTC(...v))]; }));",
        &json!(calls),
        "UTC",
    );
    for (args, node) in calls.iter().zip(expected.as_array().unwrap()) {
        let values: Vec<Value> = args.iter().map(value_of).collect();
        if !values.is_empty() {
            match builtins::call("new Date", None, &values, "Date", &[]) {
                Ok(made) => assert_eq!(
                    bits(made.date_value().unwrap()),
                    node[0],
                    "new Date({args:?})"
                ),
                // A string argument in a form of V8's legacy parser (`" 12 "`).
                Err(Thrown::Unsupported(_)) => {
                    assert!(matches!(values.as_slice(), [Value::String(_)]))
                }
                Err(other) => panic!("new Date({args:?}): {other:?}"),
            }
        }
        let utc = encode(builtins::call("Date.UTC", None, &values, "Date.UTC", &[]));
        assert_eq!(utc.as_ref(), Some(&node[1]), "Date.UTC({args:?})");
    }
}

fn time_value(rng: &mut Rng) -> f64 {
    match rng.below(6) {
        0 => *rng.pick(&[
            0.0,
            -1.0,
            8.64e15,
            -8.64e15,
            f64::NAN,
            951_782_400_000.0,
            -62_198_755_200_000.0,
            253_402_300_800_000.0,
            -62_167_219_200_001.0,
        ]),
        1 => rng.range(-8_640_000_000_000_000, 8_640_000_000_000_000) as f64,
        2 => rng.range(
            -62_198_755_200_000 - 100_000_000_000,
            -62_198_755_200_000 + 100_000_000_000,
        ) as f64,
        _ => rng.range(-5_000_000_000_000, 5_000_000_000_000) as f64,
    }
}

const GETTERS: &[&str] = &[
    "getTime",
    "valueOf",
    "getFullYear",
    "getMonth",
    "getDate",
    "getDay",
    "getHours",
    "getMinutes",
    "getSeconds",
    "getMilliseconds",
    "getUTCFullYear",
    "getUTCMonth",
    "getUTCDate",
    "getUTCDay",
    "getUTCHours",
    "getUTCMinutes",
    "getUTCSeconds",
    "getUTCMilliseconds",
    "getTimezoneOffset",
    "toISOString",
    "toJSON",
    "toUTCString",
    "toString",
    "toDateString",
    "toTimeString",
];

fn method(name: &str, time: f64, args: &[Value]) -> (Option<Json>, f64) {
    let date = Value::date(time);
    let result = encode(builtins::call(
        &format!("Date.prototype.{name}"),
        Some(&date),
        args,
        "d.f",
        &[Prototype::Object],
    ));
    (result, date.date_value().unwrap())
}

#[test]
fn getters_and_formats_match_v8() {
    let _zone = ZONE.lock().unwrap_or_else(|e| e.into_inner());
    env::set("TZ", "UTC");
    let mut rng = Rng(0x6e77_e125);
    let times: Vec<f64> = (0..3_000).map(|_| time_value(&mut rng)).collect();
    let input: Vec<Json> = times.iter().map(|&t| bits(t)).collect();
    let expected = node(
        &format!(
            "const names = {}; out(input.map((t) => {{ const d = new Date(arg(t)); return names.map((n) => attempt(() => d[n]())); }}));",
            json!(GETTERS)
        ),
        &json!(input),
        "UTC",
    );
    for (time, node) in times.iter().zip(expected.as_array().unwrap()) {
        for (name, node) in GETTERS.iter().zip(node.as_array().unwrap()) {
            assert_eq!(
                method(name, *time, &[]).0.as_ref(),
                Some(node),
                "{name} of {time}"
            );
        }
    }
}

const SETTERS: &[(&str, usize)] = &[
    ("setTime", 1),
    ("setMilliseconds", 1),
    ("setUTCMilliseconds", 1),
    ("setSeconds", 2),
    ("setUTCSeconds", 2),
    ("setMinutes", 3),
    ("setUTCMinutes", 3),
    ("setHours", 4),
    ("setUTCHours", 4),
    ("setDate", 1),
    ("setUTCDate", 1),
    ("setMonth", 2),
    ("setUTCMonth", 2),
    ("setFullYear", 3),
    ("setUTCFullYear", 3),
];

#[test]
fn setters_match_v8() {
    let _zone = ZONE.lock().unwrap_or_else(|e| e.into_inner());
    env::set("TZ", "UTC");
    let mut rng = Rng(0x5e77_e125);
    let calls: Vec<(f64, &str, Vec<Json>)> = (0..8_000)
        .map(|_| {
            let (name, max) = *rng.pick(SETTERS);
            let n = rng.range(0, max as i64) as usize;
            (
                time_value(&mut rng),
                name,
                (0..n).map(|_| part(&mut rng)).collect(),
            )
        })
        .collect();
    let input: Vec<Json> = calls
        .iter()
        .map(|(t, name, args)| json!([bits(*t), name, args]))
        .collect();
    let expected = node(
        "out(input.map(([t, n, a]) => { const d = new Date(arg(t)); const r = attempt(() => d[n](...a.map(arg))); return [r, enc(d.getTime())]; }));",
        &json!(input),
        "UTC",
    );
    for ((time, name, args), node) in calls.iter().zip(expected.as_array().unwrap()) {
        let values: Vec<Value> = args.iter().map(value_of).collect();
        let (result, after) = method(name, *time, &values);
        assert_eq!(
            result.as_ref(),
            Some(&node[0]),
            "{name}({args:?}) on {time}"
        );
        assert_eq!(
            bits(after),
            node[1],
            "{name}({args:?}) on {time}: the date after"
        );
    }
}

/// Local time is exact under every name Node reads as UTC, and refused (never wrong)
/// in another zone, where the UTC methods stay exact.
#[test]
fn local_time_follows_the_zone_or_refuses() {
    let _zone = ZONE.lock().unwrap_or_else(|e| e.into_inner());
    let mut rng = Rng(0x7a7a);
    let times: Vec<f64> = (0..200).map(|_| time_value(&mut rng)).collect();
    let input: Vec<Json> = times.iter().map(|&t| bits(t)).collect();
    let script = "out(input.map((t) => { const d = new Date(arg(t)); return [d.toString(), attempt(() => d.toTimeString()), enc(d.getHours()), enc(Date.parse('2026-01-01T10:00'))]; }));";
    for zone in [
        "UTC",
        "Etc/UTC",
        "Universal",
        "Etc/Universal",
        "Zulu",
        "Etc/Zulu",
        "UCT",
        ":UTC",
        "GMT",
        "Etc/GMT",
        "GMT0",
    ] {
        env::set("TZ", zone);
        let expected = node(script, &json!(input), zone);
        for (time, node) in times.iter().zip(expected.as_array().unwrap()) {
            assert_eq!(
                method("toString", *time, &[]).0.as_ref(),
                Some(&node[0]),
                "{zone}"
            );
            assert_eq!(
                method("toTimeString", *time, &[]).0.as_ref(),
                Some(&node[1]),
                "{zone}"
            );
            assert_eq!(
                method("getHours", *time, &[]).0.as_ref(),
                Some(&node[2]),
                "{zone}"
            );
            assert_eq!(
                date::parse_value("2026-01-01T10:00")
                    .ok()
                    .map(bits)
                    .as_ref(),
                Some(&node[3]),
                "{zone}"
            );
        }
    }
    for zone in [
        "Asia/Seoul",
        "Europe/Berlin",
        "America/New_York",
        "",
        "UTC0",
        "Etc/GMT+1",
    ] {
        env::set("TZ", zone);
        let expected = node(script, &json!(input), zone);
        for (time, node) in times.iter().zip(expected.as_array().unwrap()) {
            if time.is_nan() {
                // An invalid date needs no zone.
                assert_eq!(
                    method("toString", *time, &[]).0,
                    Some(json!("Invalid Date"))
                );
                continue;
            }
            for name in [
                "toString",
                "toDateString",
                "toTimeString",
                "getHours",
                "getDate",
                "getTimezoneOffset",
                "setHours",
            ] {
                assert_eq!(
                    method(name, *time, &[Value::Number(1.0)]).0,
                    None,
                    "{name} in {zone:?}"
                );
            }
            assert!(matches!(Value::date(*time).to_js_string(), Err(e) if e.refused().is_some()));
            for name in ["getUTCHours", "toISOString", "toUTCString", "getTime"] {
                let ours = method(name, *time, &[]).0;
                assert!(ours.is_some(), "{name} in {zone:?}");
            }
            let _ = node;
        }
        assert!(matches!(
            date::parse_value("2026-01-01T10:00"),
            Err(Thrown::Unsupported(_))
        ));
        assert_eq!(
            date::parse_value("2026-01-01T10:00Z").ok(),
            Some(1_767_261_600_000.0)
        );
        let local = builtins::call(
            "new Date",
            None,
            &[Value::Number(2026.0), Value::Number(0.0)],
            "Date",
            &[],
        );
        assert!(matches!(local, Err(Thrown::Unsupported(_))), "{zone:?}");
    }
    env::set("TZ", "UTC");
}
