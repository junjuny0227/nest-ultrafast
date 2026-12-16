//! cookie-parser 1.4.7 (`packages::cookie_parser`) checked against the real package in a
//! Node.js process on generated `Cookie` headers: `cookie` 0.7.2's parse (spaces, tabs,
//! quotes, `%`-escapes good and bad, duplicates, pairs without `=`, integer-like keys),
//! JSON cookies (`j:`), signed cookies (`s:`, valid with either secret, tampered,
//! without a `.`), and `req.secret`.
//!
//! Needs `node` on PATH and the repository's `node_modules` (cookie-parser).

use std::{
    io::Write,
    process::{Command, Stdio},
};

use nest_ultrafast_runtime::{
    js::{JsString, Object, Value},
    packages::cookie_parser::{CookieParser, sign},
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

/// Values cross as tagged JSON: strings as UTF-16 units, objects as ordered entries
/// (with whether they have a prototype), so key order and prototypes are compared too.
fn encode(v: &Value) -> Json {
    match v {
        Value::Undefined => json!({ "u": 1 }),
        Value::Null => Json::Null,
        Value::Bool(b) => json!(b),
        Value::Number(n) => json!({ "n": nest_ultrafast_runtime::js::number::to_string(*n) }),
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

const SCRIPT: &str = r#"
const repo = require('path').resolve(process.cwd(), '../..');
const cookieParser = require(repo + '/node_modules/cookie-parser');
const input = JSON.parse(require('fs').readFileSync(0, 'utf8'));
const str = (u) => String.fromCharCode(...u);
const units = (s) => Array.from({ length: s.length }, (_, i) => s.charCodeAt(i));
const enc = (v) => v === undefined ? { u: 1 } : v === null ? null : typeof v === 'boolean' ? v
  : typeof v === 'number' ? { n: String(v) } : typeof v === 'string' ? { s: units(v) }
  : Array.isArray(v) ? { a: v.map(enc) }
  : { o: Object.keys(v).map((k) => [units(k), enc(v[k])]), null: Object.getPrototypeOf(v) === null };
const parser = cookieParser(input.secrets.length === 1 ? input.secrets[0] : input.secrets);
const out = input.headers.map((h) => {
  const req = { headers: h === null ? {} : { cookie: str(h) } };
  parser(req, {}, () => {});
  return [enc(req.cookies), enc(req.signedCookies), enc(req.secret)];
});
process.stdout.write(JSON.stringify(out));
"#;

/// A small deterministic generator (xorshift).
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn pick<'a>(&mut self, items: &[&'a str]) -> &'a str {
        items[(self.next() % items.len() as u64) as usize]
    }
}

fn run(secrets: &[&str], headers: &[Option<String>]) {
    let input = json!({
        "secrets": secrets,
        "headers": headers.iter().map(|h| h.as_ref().map(|h| JsString::from(h.as_str()).units().to_vec())).collect::<Vec<_>>(),
    });
    let expected = node(SCRIPT, &input);
    let secret = if secrets.len() == 1 {
        Value::str(secrets[0])
    } else {
        Value::array(secrets.iter().map(|s| Value::str(s)).collect())
    };
    let parser = CookieParser::new(Some(&secret)).expect("a secret of strings");
    for (index, header) in headers.iter().enumerate() {
        let mut headers_object = Object::new();
        if let Some(header) = header {
            headers_object.set(JsString::from("cookie"), Value::str(header));
        }
        let mut req = Object::new();
        req.set(
            JsString::from("headers"),
            Value::from_object(headers_object),
        );
        let req = Value::from_object(req);
        parser.run(&req).expect("cookie-parser runs");
        let get = |key: &str| nest_ultrafast_runtime::js::get(&req, key).unwrap();
        let ours = json!([
            encode(&get("cookies")),
            encode(&get("signedCookies")),
            encode(&get("secret"))
        ]);
        assert_eq!(ours, expected[index], "Cookie: {header:?}");
    }
}

#[test]
fn cookie_headers_parse_like_cookie_parser() {
    let tobi = format!(
        "s:{}",
        sign(&JsString::from("tobi"), &JsString::from("keyboard cat")).to_string_lossy()
    );
    let json_signed = format!(
        "s:{}",
        sign(&JsString::from("j:{\"a\":[1,2]}"), &JsString::from("old")).to_string_lossy()
    );
    let accent = format!(
        "s:{}",
        sign(&JsString::from("héllo"), &JsString::from("keyboard cat")).to_string_lossy()
    );
    let pieces: Vec<&str> = vec![
        "a",
        "b",
        "1",
        "2",
        "10",
        "__proto__",
        "toString",
        "x y",
        "=",
        "==",
        ";",
        "; ",
        ";\t",
        " ",
        "\t",
        "\"",
        "\"v\"",
        "%20",
        "%E2%9C%93",
        "%E0%A4%A",
        "%",
        "%zz",
        "j:",
        "j:{\"k\":1}",
        "j:[1,",
        "j:0",
        "j:null",
        "j:\"s\"",
        "s:",
        "s:abc",
        "s:abc.def",
        ".",
        "é",
        "ÿ",
        "+",
        "/",
        &tobi,
        &json_signed,
        &accent,
    ];
    let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
    let mut headers: Vec<Option<String>> = vec![
        None,
        Some(String::new()),
        Some("a".into()),
        Some("a=".into()),
    ];
    for _ in 0..3000 {
        let count = 1 + rng.next() % 12;
        let mut header = String::new();
        for _ in 0..count {
            header.push_str(rng.pick(&pieces));
        }
        headers.push(Some(header));
    }
    // Pairs as browsers send them, with the signed values among them.
    for _ in 0..1000 {
        let count = 1 + rng.next() % 5;
        let pairs: Vec<String> = (0..count)
            .map(|_| {
                format!(
                    "{}={}",
                    rng.pick(&["a", "b", "sid", "1", "j"]),
                    rng.pick(&pieces)
                )
            })
            .collect();
        headers.push(Some(pairs.join("; ")));
    }
    run(&["keyboard cat", "old"], &headers);
    run(&["keyboard cat"], &headers[..200]);
}
