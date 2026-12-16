//! Node's built-ins of `js::node` (M12 slice 5) checked against a real Node.js process
//! on generated inputs: `Buffer.from`/`toString`/`byteLength` in every encoding
//! (malformed base64 and hex, lone surrogates, long strings), hashes and HMACs,
//! `node:path`, and WHATWG `URL`/`URLSearchParams` parsing and serialization.
//!
//! Needs `node` on PATH.

use std::{
    io::Write,
    process::{Command, Stdio},
};

use nest_ultrafast_runtime::{
    exception::Thrown,
    js::{JsString, Prototype, Value, builtins},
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

/// Strings cross as UTF-16 units, Buffers as hex, so lone surrogates and bytes survive.
const PRELUDE: &str = r#"
const input = JSON.parse(require('fs').readFileSync(0, 'utf8'));
const str = (u) => String.fromCharCode(...u);
const units = (s) => Array.from({ length: s.length }, (_, i) => s.charCodeAt(i));
const enc = (v) => v === undefined ? { u: 1 } : v === null ? null : typeof v === 'boolean' ? v
  : typeof v === 'number' ? { n: String(v) } : typeof v === 'string' ? { s: units(v) }
  : Buffer.isBuffer(v) ? { b: v.toString('hex') } : Array.isArray(v) ? { a: v.map(enc) } : { o: 1 };
const attempt = (f) => { try { return enc(f()); } catch (e) { return { e: e.name }; } };
const out = (v) => process.stdout.write(JSON.stringify(v));
"#;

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
        Value::Object(_) => match nest_ultrafast_runtime::js::node::bytes_of(v) {
            Some(bytes) => {
                json!({ "b": bytes.iter().map(|b| format!("{b:02x}")).collect::<String>() })
            }
            None => json!({ "o": 1 }),
        },
        other => panic!("unexpected {other:?}"),
    }
}

fn error_name(thrown: &Thrown) -> String {
    let text = match thrown {
        Thrown::Error(error) => error.text().to_owned(),
        other => panic!("not an error: {other:?}"),
    };
    let name = text.split_once(": ").map_or(text.as_str(), |(n, _)| n);
    name.split_once(" [").map_or(name, |(n, _)| n).to_owned()
}

fn call(id: &str, this: Option<&Value>, args: &[Value]) -> Result<Value, Thrown> {
    builtins::call(id, this, args, "x.f", &[Prototype::String])
}

fn attempt(result: Result<Value, Thrown>) -> Json {
    match result {
        Ok(value) => encode(&value),
        Err(thrown) => json!({ "e": error_name(&thrown) }),
    }
}

fn js(units: &[u16]) -> Value {
    Value::String(JsString::from_units(units.to_vec()))
}

/// A small deterministic generator.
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

    fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len())]
    }

    /// A string of units drawn from `alphabet` (any UTF-16 units).
    fn units(&mut self, alphabet: &[u16], len: usize) -> Vec<u16> {
        (0..len).map(|_| *self.pick(alphabet)).collect()
    }
}

fn alphabet(text: &str, extra: &[u16]) -> Vec<u16> {
    text.encode_utf16().chain(extra.iter().copied()).collect()
}

#[test]
fn buffer_encodings_match_node() {
    let mut rng = Rng(0x5eed_0005);
    let base64 = alphabet(
        "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/-_=== \n\t\r\u{c}.%*é",
        &[0x0141, 0x013D, 0x1C3D, 0xD800, 0x00FF, 0x0100],
    );
    let hex = alphabet("0123456789abcdefABCDEFxg G", &[0x0141, 0x0130, 0xD83D]);
    let text = alphabet(
        "aé😀 z\0~",
        &[
            0xD800, 0xDC00, 0xD83D, 0xDE00, 0xFFFF, 0x0080, 0x00FF, 0x0100,
        ],
    );
    let encodings = [
        "utf8",
        "utf-8",
        "UTF8",
        "hex",
        "HEX",
        "base64",
        "Base64",
        "base64url",
        "latin1",
        "binary",
        "ascii",
        "ucs2",
        "ucs-2",
        "utf16le",
        "UTF-16LE",
        "nope",
        "",
    ];
    let mut inputs = Vec::new();
    for i in 0..4000 {
        let encoding = *rng.pick(&encodings);
        let len = if i % 40 == 0 {
            1000 + rng.below(500)
        } else {
            rng.below(24)
        };
        let source = if encoding.to_ascii_lowercase().contains("base64") {
            &base64
        } else if encoding.eq_ignore_ascii_case("hex") {
            &hex
        } else {
            &text
        };
        let units = rng.units(source, len);
        let bytes: Vec<u8> = (0..rng.below(20)).map(|_| rng.next() as u8).collect();
        inputs.push((units, encoding.to_owned(), bytes));
    }
    let payload: Vec<Json> = inputs
        .iter()
        .map(|(units, encoding, bytes)| json!([units, encoding, bytes]))
        .collect();
    let expected = node(
        &format!(
            "{PRELUDE}
out(input.map(([u, e, b]) => [
  attempt(() => Buffer.from(str(u), e)),
  attempt(() => Buffer.byteLength(str(u), e)),
  attempt(() => Buffer.from(b).toString(e)),
  attempt(() => Buffer.from(b).toString(e, 1, 7)),
]));"
        ),
        &Json::Array(payload),
    );
    let mut differ = 0;
    for (i, (units, encoding, bytes)) in inputs.iter().enumerate() {
        let encoding = Value::str(encoding);
        let buffer = Value::array(bytes.iter().map(|&b| Value::Number(f64::from(b))).collect());
        let from = call("Buffer.from", None, &[buffer]).unwrap();
        let actual = json!([
            attempt(call("Buffer.from", None, &[js(units), encoding.clone()])),
            attempt(call(
                "Buffer.byteLength",
                None,
                &[js(units), encoding.clone()]
            )),
            attempt(call(
                "Buffer.prototype.toString",
                Some(&from),
                std::slice::from_ref(&encoding)
            )),
            attempt(call(
                "Buffer.prototype.toString",
                Some(&from),
                &[encoding.clone(), Value::Number(1.0), Value::Number(7.0)]
            )),
        ]);
        if actual != expected[i] {
            differ += 1;
            if differ <= 5 {
                eprintln!(
                    "{units:?} {encoding:?} {bytes:?}\n  node {}\n  ours {actual}",
                    expected[i]
                );
            }
        }
    }
    assert_eq!(differ, 0, "{differ} of {} differ", inputs.len());
}

#[test]
fn hashes_match_node() {
    let mut rng = Rng(0xa5_0001);
    let text = alphabet("ab é😀0f", &[0xD800, 0xDC00]);
    let algorithms = [
        "md5", "sha1", "sha224", "sha256", "sha384", "sha512", "SHA256", "RSA-SHA1", "sha2-512",
    ];
    let outputs = [
        "",
        "hex",
        "base64",
        "base64url",
        "latin1",
        "utf8",
        "ascii",
        "ucs2",
        "HEX",
        "buffer",
        "nope",
    ];
    // (algorithm, HMAC, updates, key, digest encoding)
    type HashCase = (String, bool, Vec<Vec<u16>>, Vec<u16>, String);
    let inputs: Vec<HashCase> = (0..600)
        .map(|_| {
            let parts = (0..rng.below(4)).map(|_| {
                let len = rng.below(80);
                rng.units(&text, len)
            });
            let parts: Vec<Vec<u16>> = parts.collect();
            let key_len = rng.below(160);
            (
                (*rng.pick(&algorithms)).to_owned(),
                rng.below(2) == 0,
                parts,
                rng.units(&text, key_len),
                (*rng.pick(&outputs)).to_owned(),
            )
        })
        .collect();
    let payload: Vec<Json> = inputs
        .iter()
        .map(|(alg, hmac, parts, key, out)| json!([alg, hmac, parts, key, out]))
        .collect();
    let expected = node(
        &format!(
            "{PRELUDE}
const crypto = require('crypto');
out(input.map(([alg, hmac, parts, key, o]) => attempt(() => {{
  const h = hmac ? crypto.createHmac(alg, str(key)) : crypto.createHash(alg);
  for (const p of parts) h.update(str(p));
  return o === '' ? h.digest() : h.digest(o);
}})));"
        ),
        &Json::Array(payload),
    );
    for (i, (alg, hmac, parts, key, out)) in inputs.iter().enumerate() {
        let hash = if *hmac {
            call("crypto.createHmac", None, &[Value::str(alg), js(key)])
        } else {
            call("crypto.createHash", None, &[Value::str(alg)])
        }
        .unwrap();
        for part in parts {
            call("Hash.prototype.update", Some(&hash), &[js(part)]).unwrap();
        }
        let args = if out.is_empty() {
            vec![]
        } else {
            vec![Value::str(out)]
        };
        let actual = attempt(call("Hash.prototype.digest", Some(&hash), &args));
        assert_eq!(actual, expected[i], "{alg} hmac={hmac} {parts:?} -> {out}");
    }
}

/// `hash.update(string, inputEncoding)` decodes the string like `Buffer.from`, malformed
/// base64 and hex (characters above U+00FF) included.
#[test]
fn hash_update_encodings_match_node() {
    let mut rng = Rng(0xa5_0002);
    let base64 = alphabet(
        "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/-_== \n.%",
        &[0x0141, 0x013D, 0x012B, 0x0100, 0x00FF, 0xD800],
    );
    let hex = alphabet(
        "0123456789abcdefABCDEFxg ",
        &[0x0141, 0x0130, 0x0161, 0x00E9],
    );
    let encodings = [
        "base64",
        "base64url",
        "BASE64",
        "hex",
        "Hex",
        "latin1",
        "ucs2",
    ];
    let inputs: Vec<(String, String, Vec<u16>)> = (0..600)
        .map(|_| {
            let encoding = (*rng.pick(&encodings)).to_owned();
            let len = rng.below(40);
            let source = if encoding.eq_ignore_ascii_case("hex") {
                &hex
            } else {
                &base64
            };
            let units = rng.units(source, len);
            ((*rng.pick(&["sha1", "sha256"])).to_owned(), encoding, units)
        })
        .collect();
    let payload: Vec<Json> = inputs
        .iter()
        .map(|(alg, encoding, units)| json!([alg, encoding, units]))
        .collect();
    let expected = node(
        &format!(
            "{PRELUDE}
const crypto = require('crypto');
out(input.map(([alg, e, u]) => attempt(() => crypto.createHash(alg).update(str(u), e).digest('hex'))));"
        ),
        &Json::Array(payload),
    );
    for (i, (alg, encoding, units)) in inputs.iter().enumerate() {
        let hash = call("crypto.createHash", None, &[Value::str(alg)]).unwrap();
        let actual = attempt(
            call(
                "Hash.prototype.update",
                Some(&hash),
                &[js(units), Value::str(encoding)],
            )
            .and_then(|hash| call("Hash.prototype.digest", Some(&hash), &[Value::str("hex")])),
        );
        assert_eq!(actual, expected[i], "{alg} {encoding} {units:?}");
    }
}

#[test]
fn paths_match_node() {
    let mut rng = Rng(0x9a7b_0003);
    let segments = [
        "a",
        "b",
        "..",
        ".",
        "/",
        "//",
        "x.js",
        ".env",
        "",
        "a/b/",
        "/abs",
        "dir//c",
        "f.tar.gz",
        "..x",
        "é",
        "b.",
        ".x.",
        "/..",
        "a/./b/../c",
    ];
    let path = |rng: &mut Rng| {
        let n = 1 + rng.below(4);
        (0..n)
            .map(|_| *rng.pick(&segments))
            .collect::<Vec<_>>()
            .join(rng.pick::<&str>(&["", "/", "/"]))
    };
    let functions = [
        "join",
        "resolve",
        "normalize",
        "isAbsolute",
        "dirname",
        "basename",
        "extname",
        "relative",
    ];
    let inputs: Vec<(String, Vec<String>)> = (0..3000)
        .map(|_| {
            let function = (*rng.pick(&functions)).to_owned();
            let count = match function.as_str() {
                "join" | "resolve" => rng.below(4),
                "relative" => 2,
                "basename" => 1 + rng.below(2),
                _ => 1,
            };
            let args = (0..count).map(|_| path(&mut rng)).collect();
            (function, args)
        })
        .collect();
    let payload: Vec<Json> = inputs.iter().map(|(f, a)| json!([f, a])).collect();
    let expected = node(
        &format!(
            "{PRELUDE}\nconst path = require('path');\nout(input.map(([f, a]) => attempt(() => path[f](...a))));"
        ),
        &Json::Array(payload),
    );
    for (i, (function, args)) in inputs.iter().enumerate() {
        let args: Vec<Value> = args.iter().map(|a| Value::str(a)).collect();
        let actual = attempt(call(&format!("path.{function}"), None, &args));
        assert_eq!(actual, expected[i], "path.{function}({args:?})");
    }
}

/// Every getter of `new URL(input, base)`, or the error's name; `R` where the runtime
/// refuses (a host that needs IDNA).
const URL_GETTERS: [&str; 12] = [
    "href",
    "origin",
    "protocol",
    "username",
    "password",
    "host",
    "hostname",
    "port",
    "pathname",
    "search",
    "hash",
    "searchParams",
];

fn url_parts(input: &[u16], base: Option<&[u16]>) -> Json {
    let mut args = vec![js(input)];
    if let Some(base) = base {
        args.push(js(base));
    }
    let url = match call("new URL", None, &args) {
        Ok(url) => url,
        Err(Thrown::Unsupported(_)) => return json!("R"),
        Err(thrown) => return json!({ "e": error_name(&thrown) }),
    };
    let Value::Object(object) = &url else {
        unreachable!()
    };
    let mut parts = Vec::new();
    for getter in URL_GETTERS {
        let value = nest_ultrafast_runtime::js::get(&url, getter).unwrap();
        parts.push(if getter == "searchParams" {
            encode(&call("URLSearchParams.prototype.toString", Some(&value), &[]).unwrap())
        } else {
            encode(&value)
        });
    }
    let _ = object;
    Json::Array(parts)
}

#[test]
fn urls_match_node() {
    let mut rng = Rng(0x0717_0005);
    let schemes = [
        "http://",
        "https://",
        "HTTP://",
        "ws://",
        "wss://",
        "ftp://",
        "file://",
        "file:",
        "x:",
        "x://",
        "data:",
        "mailto:",
        "blob:https://",
        "",
        "//",
        "http:",
        "http:/",
        "https:\\\\",
        "sc://",
    ];
    let users = ["", "", "u@", "u:p@", ":@", "@", "u%40x:p:q@", "a b@"];
    let hosts = [
        "a.com",
        "A.CoM",
        "a.com.",
        "127.0.0.1",
        "127.1",
        "0x7f.1",
        "0",
        "1.2.3.4.5",
        "256.1.1.1",
        "[::1]",
        "[2001:DB8::1]",
        "[::ffff:1.2.3.4]",
        "[1::",
        "%41.com",
        "a%2eb",
        "",
        "a b",
        "a<b",
        "xn--nxasmq6b",
        "ñ.com",
        "localhost",
        "-a-.b",
        "a_b",
        "09",
        "0x",
        "1.2.3.09",
    ];
    let ports = [
        "", "", ":80", ":443", ":8080", ":", ":65535", ":65536", ":080", ":x",
    ];
    let paths = [
        "",
        "/",
        "/a/../b",
        "/./c/",
        "/a b",
        "/%7e%41/%zz",
        "\\x\\y",
        "/é",
        "/a/%2e%2E/b",
        "/{}|^`",
        "//double",
        "/;p",
        "/\t/\n",
    ];
    let queries = [
        "", "?", "?a=1&b=2", "?q=a b", "?é=%20", "?'\"<>", "?#", "?a=%zz+x",
    ];
    let hashes = ["", "#", "#f", "#a b", "#é%", "#x#y"];
    let bases: [Option<&str>; 6] = [
        None,
        None,
        None,
        Some("http://a/b/c/d;p?q"),
        Some("file:///tmp/a"),
        Some("x:opaque"),
    ];
    let mut inputs = Vec::new();
    for _ in 0..4000 {
        let mut text = String::new();
        if rng.below(10) == 0 {
            text.push_str(rng.pick::<&str>(&["  ", "\t", "\u{0}"]));
        }
        for part in [
            &schemes[..],
            &users,
            &hosts,
            &ports,
            &paths,
            &queries,
            &hashes,
        ] {
            text.push_str(rng.pick::<&str>(part));
        }
        let base = *rng.pick(&bases);
        inputs.push((
            text.encode_utf16().collect::<Vec<u16>>(),
            base.map(|b| b.encode_utf16().collect::<Vec<u16>>()),
        ));
    }
    let payload: Vec<Json> = inputs.iter().map(|(i, b)| json!([i, b])).collect();
    let expected = node(
        &format!(
            "{PRELUDE}
const getters = {URL_GETTERS:?};
out([process.versions.ada, ...input.map(([i, b]) => {{
  let url;
  try {{ url = b === null ? new URL(str(i)) : new URL(str(i), str(b)); }} catch (e) {{ return {{ e: e.name }}; }}
  return getters.map((g) => enc(g === 'searchParams' ? url.searchParams.toString() : url[g]));
}})]);"
        ),
        &Json::Array(payload),
    );
    // Node 26 has ada 4, which follows the URL Standard of 2025 as the `url` crate does:
    // `{`, `}`, `|`, `^` and `` ` `` are in the path percent-encode set, and relative
    // input resolves against a base with an opaque path. CI's Node 22 (ada 2.9) differs
    // there, so on it such inputs are skipped.
    let ada = expected[0].as_str().unwrap_or_default().to_owned();
    let (mut refused, mut differ, mut skipped) = (0, 0, 0);
    for (i, (input, base)) in inputs.iter().enumerate() {
        let i = i + 1;
        if !ada.starts_with("4.")
            && (String::from_utf16_lossy(input).contains(['{', '}', '|', '^', '`'])
                || base
                    .as_ref()
                    .is_some_and(|b| String::from_utf16_lossy(b) == "x:opaque"))
        {
            skipped += 1;
            continue;
        }
        let actual = url_parts(input, base.as_deref());
        if actual == json!("R") {
            refused += 1;
            continue;
        }
        if actual != expected[i] {
            differ += 1;
            if differ <= 8 {
                eprintln!(
                    "{:?} base {:?}\n  node {}\n  ours {actual}",
                    String::from_utf16_lossy(input),
                    base.as_ref().map(|b| String::from_utf16_lossy(b)),
                    expected[i]
                );
            }
        }
    }
    eprintln!(
        "{refused} of {} refused, {skipped} skipped (ada {ada})",
        inputs.len()
    );
    assert_eq!(differ, 0, "{differ} of {} differ", inputs.len());
    if ada.starts_with("4.") {
        assert_eq!(skipped, 0);
    }
}

#[test]
fn search_params_match_node() {
    let mut rng = Rng(0x5ea7_c4ff);
    let alphabet = alphabet("ab=&+% ?é*-._~", &[0xD800, 0xDC00, 0x0041]);
    let ops = ["append", "set", "delete", "get", "getAll", "has"];
    // (init, [(method, name, value, on the copy)])
    type ParamsCase = (Vec<u16>, Vec<(String, Vec<u16>, Vec<u16>, bool)>);
    let inputs: Vec<ParamsCase> = (0..1500)
        .map(|_| {
            let init_len = rng.below(16);
            let init = rng.units(&alphabet, init_len);
            let steps = (0..rng.below(6))
                .map(|_| {
                    let (n, v) = (rng.below(3), rng.below(4));
                    (
                        (*rng.pick(&ops)).to_owned(),
                        rng.units(&alphabet, n),
                        rng.units(&alphabet, v),
                        rng.below(3) == 0,
                    )
                })
                .collect();
            (init, steps)
        })
        .collect();
    let payload: Vec<Json> = inputs.iter().map(|(i, s)| json!([i, s])).collect();
    let expected = node(
        &format!(
            "{PRELUDE}
out(input.map(([init, steps]) => {{
  const p = new URLSearchParams(str(init));
  const results = steps.map(([op, n, v, two]) => enc(['append', 'set'].includes(op) || (two && ['delete', 'has'].includes(op)) ? p[op](str(n), str(v)) : p[op](str(n))));
  return [results, enc(p.toString()), enc(p.size)];
}}));"
        ),
        &Json::Array(payload),
    );
    for (i, (init, steps)) in inputs.iter().enumerate() {
        let params = call("new URLSearchParams", None, &[js(init)]).unwrap();
        let results: Vec<Json> = steps
            .iter()
            .map(|(op, n, v, two)| {
                let args = if ["append", "set"].contains(&op.as_str())
                    || (*two && ["delete", "has"].contains(&op.as_str()))
                {
                    vec![js(n), js(v)]
                } else {
                    vec![js(n)]
                };
                encode(
                    &call(
                        &format!("URLSearchParams.prototype.{op}"),
                        Some(&params),
                        &args,
                    )
                    .unwrap(),
                )
            })
            .collect();
        let string = call("URLSearchParams.prototype.toString", Some(&params), &[]).unwrap();
        let size = nest_ultrafast_runtime::js::get(&params, "size").unwrap();
        let actual = json!([results, encode(&string), encode(&size)]);
        assert_eq!(
            actual,
            expected[i],
            "{:?} {steps:?}",
            String::from_utf16_lossy(init)
        );
    }
}
