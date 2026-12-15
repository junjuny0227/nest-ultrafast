//! What `@nestjs/jwt` 12.0.5 runs on, checked against a real Node.js process and the
//! packages it installs: jsonwebtoken's `sign`, `verify` and `decode` (with jws, jwa and
//! Node's HMAC) and ms's `parse`, on generated inputs. Needs `node` on PATH and
//! `npm install` at the repository root.

use std::{
    io::Write,
    path::PathBuf,
    process::{Command, Stdio},
};

use nest_ultrafast_runtime::{
    Thrown,
    js::{JsString, Value, json},
    packages::jwt::{decode, ms, sign, verify},
};
use serde_json::{Value as Json, json};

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

/// `@nestjs/jwt`'s jsonwebtoken (and ms, as jsonwebtoken loads it), resolved as Node
/// loads them. `UNDEFINED` stands for `undefined` in the JSON input.
const PRELUDE: &str = r#"
const input = JSON.parse(require('fs').readFileSync(0, 'utf8'));
const out = (v) => process.stdout.write(JSON.stringify(v));
const jwtRequire = require('module').createRequire(require('path').resolve('node_modules/@nestjs/jwt/package.json'));
const jsonwebtoken = jwtRequire('jsonwebtoken');
const ms = require('module').createRequire(jwtRequire.resolve('jsonwebtoken'))('ms');
const crypto = require('crypto');
const U = (v) => (v === '\u0000undefined' ? undefined : v);
const run = (f) => { try { const r = f(); return r === undefined ? 'undefined' : JSON.stringify(r); } catch (e) { return 'ERR ' + String(e); } };
"#;

const UNDEFINED: &str = "\u{0}undefined";

/// A JSON input as the value JavaScript code would hold.
fn value(input: &Json) -> Value {
    if input.as_str() == Some(UNDEFINED) {
        return Value::Undefined;
    }
    json::parse(&JsString::from(input.to_string())).expect("JSON")
}

/// What the Node side prints for one call.
fn shown(result: Result<Value, Thrown>) -> String {
    match result {
        Ok(Value::Undefined) => "undefined".to_owned(),
        Ok(value) => json::stringify(&value).unwrap().unwrap().to_string_lossy(),
        Err(Thrown::Error(text)) => format!("ERR {text}"),
        Err(other) => format!("REFUSED {other:?}"),
    }
}

fn compare(what: &str, inputs: &[Json], expected: &Json, actual: &[String]) {
    let expected = expected.as_array().unwrap();
    assert_eq!(expected.len(), actual.len());
    let failures: Vec<String> = inputs
        .iter()
        .zip(expected.iter().zip(actual))
        .filter(|(_, (e, a))| e.as_str() != Some(a.as_str()))
        .map(|(input, (e, a))| format!("{what} {input}: node {e}, ours {a}"))
        .collect();
    assert!(
        failures.is_empty(),
        "{} of {} differ:\n{}",
        failures.len(),
        actual.len(),
        failures.join("\n")
    );
}

#[test]
fn ms_parse_is_ms() {
    let mut inputs: Vec<String> = [
        "1d",
        "7 days",
        "1.5h",
        ".5s",
        "-1m",
        "10",
        "10 ",
        "2 YRS",
        "1.",
        "d",
        "1 d ",
        "1e3",
        "1x",
        " 1",
        "+1",
        "1..2",
        "1.2.3",
        "1ſ",
        "1K",
        "100ms",
        "1 msecs",
        "3 Minutes",
        "5 weeks",
        "1y",
        "0.000001s",
        "-.5h",
        "1   hrs",
        "1hr",
        "1sec",
        "2 mins",
        "1millisecond",
        "1 \t s",
        "１d",
        "1\u{a0}d",
        "-",
        ".",
        "-.",
        "0",
        "-0",
        "00.5d",
        "1d\n",
        "123456789012345678901234567890d",
    ]
    .iter()
    .map(|s| (*s).to_owned())
    .collect();
    inputs.push("1".repeat(100));
    inputs.push("1".repeat(101));
    let units = [
        "",
        "ms",
        "msec",
        "msecs",
        "millisecond",
        "milliseconds",
        "s",
        "sec",
        "secs",
        "second",
        "seconds",
        "m",
        "min",
        "mins",
        "minute",
        "minutes",
        "h",
        "hr",
        "hrs",
        "hour",
        "hours",
        "d",
        "day",
        "days",
        "w",
        "week",
        "weeks",
        "y",
        "yr",
        "yrs",
        "year",
        "years",
        "Days",
        "HOURS",
        "mS",
        "sx",
        "dd",
    ];
    for number in ["1", "2.5", "-3", ".25", "10.0", "0.1"] {
        for separator in ["", " ", "  "] {
            for unit in units {
                inputs.push(format!("{number}{separator}{unit}"));
            }
        }
    }
    let json_inputs: Vec<Json> = inputs.iter().map(|s| json!(s)).collect();
    let expected = node(
        &format!("{PRELUDE} out(input.map((s) => run(() => ms(s))));"),
        &json!(inputs),
    );
    let actual: Vec<String> = inputs
        .iter()
        .map(|s| match ms::parse(&JsString::from(s.as_str())) {
            Some(n) => json::stringify(&Value::Number(n))
                .unwrap()
                .unwrap()
                .to_string_lossy(),
            None => "undefined".to_owned(),
        })
        .collect();
    compare("ms", &json_inputs, &expected, &actual);
}

#[test]
fn sign_is_jsonwebtokens() {
    let iat = json!({ "sub": "1", "iat": 1_700_000_000 });
    let cases: Vec<Json> = vec![
        json!([iat, "secret", { "expiresIn": "1h" }]),
        json!([iat, "secret", { "expiresIn": 3600 }]),
        json!([{ "a": 1, "iat": 1_700_000_000 }, "s", { "notBefore": "2 days", "expiresIn": "7d", "audience": "aud", "issuer": "iss", "subject": "sub", "jwtid": "id" }]),
        json!([{ "iat": 1_700_000_000, "aud": "x" }, "s", { "audience": "y" }]),
        json!([{ "iat": 1_700_000_000, "exp": 5 }, "s", { "expiresIn": "1h" }]),
        json!([{ "iat": 1_700_000_000, "nbf": 5 }, "s", { "notBefore": 1 }]),
        json!([{ "iat": "x" }, "s", {}]),
        json!([{ "exp": "x", "iat": 1 }, "s", {}]),
        json!(["hello", "s", {}]),
        json!(["hello", "s", { "expiresIn": 1, "subject": "x" }]),
        json!([42, "s", {}]),
        json!([1.5e300, "s", {}]),
        json!([true, "s", {}]),
        json!([iat, "", {}]),
        json!([iat, 123, {}]),
        json!([iat, true, {}]),
        json!([iat, UNDEFINED, {}]),
        json!([iat, "s", { "algorithm": "HS384" }]),
        json!([iat, "s", { "algorithm": "HS512" }]),
        json!([iat, "s", { "algorithm": "RS256" }]),
        json!([iat, "s", { "algorithm": "ES256" }]),
        json!([iat, "s", { "algorithm": "none" }]),
        json!([iat, "", { "algorithm": "none" }]),
        json!([iat, null, { "algorithm": "none" }]),
        json!([iat, UNDEFINED, { "algorithm": "none" }]),
        json!([UNDEFINED, "s", {}]),
        json!([[1, 2], "s", {}]),
        json!([null, "s", {}]),
        json!([iat, "s", { "expiresIn": "" }]),
        json!([iat, "s", { "expiresIn": 1.5 }]),
        json!([iat, "s", { "expiresIn": "abc" }]),
        json!([iat, "s", { "expiresIn": UNDEFINED }]),
        json!([iat, "s", { "notBefore": "abc" }]),
        json!([iat, "s", { "foo": 1 }]),
        json!([iat, "s", { "noTimestamp": true }]),
        json!([iat, "s", { "noTimestamp": "yes" }]),
        json!([{ "iat": 1_700_000_000, "é": "ü😀", "x": "\u{2028}<>&'\"\\" }, "sécret 🔑", {}]),
        json!([iat, "s", { "keyid": "k1" }]),
        json!([iat, "s", { "keyid": 5 }]),
        json!([iat, "s", { "header": { "typ": "x", "foo": 1, "kid": "é" } }]),
        json!([iat, "s", { "header": { "alg": "HS512" } }]),
        json!([iat, "s", { "algorithm": "HS999" }]),
        json!([{ "iat": 0, "a": 1 }, "s", { "noTimestamp": true }]),
        json!([iat, "s", { "audience": ["a", "b"] }]),
        json!([iat, "s", { "audience": 5 }]),
        json!([iat, "s", { "issuer": 5 }]),
        json!([iat, "s", { "subject": null }]),
        json!([iat, "s", { "jwtid": ["x"] }]),
        json!([iat, "s", { "expiresIn": "1.5 hours", "notBefore": -10 }]),
        json!([{ "iat": 1_700_000_000.5 }, "s", { "expiresIn": "1m" }]),
        json!([{ "iat": 1_700_000_000, "10": "x", "b": 2, "2": "y" }, "s", {}]),
        json!([{ "iat": 1_700_000_000, "nested": { "a": [1, { "b": null }] }, "n": -0.0, "big": 1e21, "small": 1e-7 }, "s", {}]),
        json!([iat, "s", { "encoding": 5 }]),
        json!([iat, "s", { "encoding": "utf8" }]),
        json!([iat, "s", { "mutatePayload": "x" }]),
        json!([iat, "s", { "mutatePayload": true, "expiresIn": 10 }]),
        json!([iat, "s", { "allowInsecureKeySizes": 1 }]),
        json!([iat, "s", { "expiresIn": 1e21 }]),
        json!([iat, "s", { "expiresIn": -5 }]),
        json!([iat, "s", { "expiresIn": "-5s" }]),
        json!([iat, "s", { "expiresIn": "1y" }]),
        json!([iat, "s", { "audience": "a", "expiresIn": "x" }]),
        json!([iat, "s", { "header": { "x": 1 }, "algorithm": 5 }]),
        json!([iat, "s", { "header": { "alg": null } }]),
        json!([iat, "s", { "header": { "alg": "HS1" } }]),
        json!([iat, "s", { "header": { "alg": "none" } }]),
        json!([iat, "s", UNDEFINED]),
        json!([iat, "s", null]),
    ];
    let expected = node(
        &format!(
            "{PRELUDE} out(input.map(([p, s, o]) => run(() => jsonwebtoken.sign(U(p), U(s), U(o)))));"
        ),
        &json!(cases),
    );
    let actual: Vec<String> = cases
        .iter()
        .map(|case| shown(sign(&value(&case[0]), &value(&case[1]), &value(&case[2]))))
        .collect();
    compare("sign", &cases, &expected, &actual);
}

/// Tokens made by jsonwebtoken, and by hand (any header and payload text, signed with
/// HMAC-SHA256 under `secret`, or with the given signature part).
fn tokens() -> Json {
    let signed = |payload: Json, options: Json| json!({ "sign": [payload, "secret", options] });
    let raw = |header: &str, payload: &str| json!({ "raw": [header, payload, "secret"] });
    let iat = 1_700_000_000;
    json!([
        signed(
            json!({ "sub": "1", "iat": iat }),
            json!({ "expiresIn": "1h" })
        ),
        signed(
            json!({ "sub": "1", "iat": iat }),
            json!({ "expiresIn": "1h", "algorithm": "HS384" })
        ),
        signed(
            json!({ "sub": "1", "iat": iat }),
            json!({ "expiresIn": "1h", "algorithm": "HS512" })
        ),
        signed(
            json!({ "iat": iat }),
            json!({ "notBefore": 4_000_000_000_i64 - iat })
        ),
        signed(
            json!({ "iat": iat }),
            json!({ "expiresIn": 4_000_000_000_i64 - iat, "audience": ["aud", "other"], "issuer": "iss", "subject": "sub", "jwtid": "jti" })
        ),
        signed(json!({ "iat": iat, "nonce": "n1" }), json!({})),
        signed(json!({ "a": 1 }), json!({ "noTimestamp": true })),
        signed(json!({ "iat": iat }), json!({ "algorithm": "none" })),
        signed(json!("plain text"), json!({})),
        raw(r#"{"alg":"HS256","typ":"JWT"}"#, "not json"),
        raw(r#"{"alg":"HS256","typ":"JWT"}"#, ""),
        raw(r#"{"alg":"HS256","typ":"JWT"}"#, "{\"a\":1,}"),
        raw(r#"{"alg":"HS256","typ":"JWT"}"#, "[1,2]"),
        raw(r#"{"alg":"HS256","typ":"JWT"}"#, "\"str\""),
        raw(r#"{"alg":"HS256"}"#, "plain text"),
        raw(r#"{"alg":"HS256"}"#, "{\"nbf\":\"x\"}"),
        raw(r#"{"alg":"HS256"}"#, "{\"exp\":\"x\"}"),
        raw(r#"{"alg":"HS256"}"#, "{\"exp\":1e400}"),
        raw(r#"{"alg":"HS256"}"#, "{\"iat\":\"x\",\"aud\":[\"aud\"]}"),
        raw(r#"{"alg":"HS256"}"#, "null"),
        raw(r#"{"alg":"RS256","typ":"JWT"}"#, "{}"),
        raw(
            r#"{"alg":"HS256","typ":"JWT"}"#,
            "{\"__proto__\":{\"x\":1},\"é\":\"\u{fffd}\"}"
        ),
        raw("0", "{}"),
        raw("\"x\"", "{}"),
        raw("[1]", "{}"),
        raw("garbage", "{}"),
        raw(r#"{"typ":"JWT"}"#, "{}"),
        raw(r#"{"alg":5}"#, "{}"),
        raw(r#"{"alg":null}"#, "{}"),
        raw(r#"{"alg":"HS1"}"#, "{}"),
        "",
        "a.b",
        "a.b.c.d",
        "abc",
        "a.b.c",
        "..",
        "a..c",
        "%%%.b.c",
        "eyJhbGciOiJIUzI1NiJ9.e30.",
        5,
        null,
        UNDEFINED,
    ])
}

/// The token list with each `{ sign }` / `{ raw }` entry made by Node.
fn made_tokens() -> Json {
    node(
        &format!(
            "{PRELUDE}
            const b64 = (s, enc) => Buffer.from(s, enc).toString('base64url');
            out(input.map((t) => {{
              if (t && t.sign) return jsonwebtoken.sign(...t.sign);
              if (t && t.raw) {{
                const [h, p, s] = t.raw;
                const secured = b64(h, 'latin1') + '.' + b64(p, 'utf8');
                return secured + '.' + crypto.createHmac('sha256', s).update(secured).digest('base64url');
              }}
              return t;
            }}));"
        ),
        &tokens(),
    )
}

#[test]
fn verify_is_jsonwebtokens() {
    let tokens = made_tokens();
    let secrets = [
        json!("secret"),
        json!("other"),
        json!(""),
        json!(null),
        json!(UNDEFINED),
        json!(5),
    ];
    let options = [
        json!({}),
        json!({ "clockTimestamp": 1_700_000_001 }),
        json!({ "clockTimestamp": 1_700_003_600 }),
        json!({ "clockTimestamp": "x" }),
        json!({ "nonce": " " }),
        json!({ "nonce": "n1" }),
        json!({ "nonce": "n2" }),
        json!({ "allowInvalidAsymmetricKeyTypes": 1 }),
        json!({ "algorithms": ["HS384"] }),
        json!({ "algorithms": ["HS256", "none"] }),
        json!({ "algorithms": "HS256" }),
        json!({ "algorithms": ["none"] }),
        json!({ "algorithms": ["RS256"] }),
        json!({ "algorithms": [null, "HS256"] }),
        json!({ "algorithms": ["HS1"] }),
        json!({ "audience": "aud" }),
        json!({ "audience": ["x", "aud"] }),
        json!({ "audience": ["no", null, 5] }),
        json!({ "issuer": "iss" }),
        json!({ "issuer": ["a", "b"] }),
        json!({ "issuer": 5 }),
        json!({ "subject": "no" }),
        json!({ "jwtid": "no" }),
        json!({ "maxAge": "1h", "clockTimestamp": 1_700_000_100 }),
        json!({ "maxAge": "1h", "clockTimestamp": 1_700_003_600 }),
        json!({ "maxAge": 60 }),
        json!({ "maxAge": "nope" }),
        json!({ "complete": true }),
        json!({ "complete": "true" }),
        json!({ "ignoreExpiration": true }),
        json!({ "ignoreNotBefore": true, "ignoreExpiration": 1 }),
        json!({ "clockTolerance": 10, "clockTimestamp": 1_700_003_605 }),
        json!({ "clockTolerance": 10, "clockTimestamp": 1_700_003_615 }),
        json!(UNDEFINED),
    ];
    let mut cases = Vec::new();
    for token in tokens.as_array().unwrap() {
        for secret in &secrets {
            for option in &options {
                cases.push(json!([token, secret, option]));
            }
        }
    }
    let expected = node(
        &format!(
            "{PRELUDE} out(input.map(([t, s, o]) => run(() => jsonwebtoken.verify(U(t), U(s), U(o)))));"
        ),
        &json!(cases),
    );
    let actual: Vec<String> = cases
        .iter()
        .map(|case| shown(verify(&value(&case[0]), &value(&case[1]), &value(&case[2]))))
        .collect();
    compare("verify", &cases, &expected, &actual);
}

#[test]
fn decode_is_jsonwebtokens() {
    let tokens = made_tokens();
    let options = [
        json!({}),
        json!({ "complete": true }),
        json!({ "json": true }),
        json!({ "json": true, "complete": true }),
        json!(null),
        json!("x"),
        json!(UNDEFINED),
    ];
    let mut cases = Vec::new();
    for token in
        tokens
            .as_array()
            .unwrap()
            .iter()
            .chain(&[json!({ "a": 1 }), json!([1]), json!(true)])
    {
        for option in &options {
            cases.push(json!([token, option]));
        }
    }
    let expected = node(
        &format!(
            "{PRELUDE} out(input.map(([t, o]) => run(() => jsonwebtoken.decode(U(t), U(o)))));"
        ),
        &json!(cases),
    );
    let actual: Vec<String> = cases
        .iter()
        .map(|case| shown(decode(&value(&case[0]), &value(&case[1]))))
        .collect();
    compare("decode", &cases, &expected, &actual);
}
