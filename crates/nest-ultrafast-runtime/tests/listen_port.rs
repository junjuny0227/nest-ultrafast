//! `listen_port`: the port Node's `server.listen(value)` reads from a value the
//! bootstrap computed (`app.listen(config.get('PORT'))`), checked against a real
//! Node.js process. Node's `_listen2` is replaced so that nothing is bound: it gets the
//! port (or, for a pipe name, `-1` and the path) that `listen()` decided on.
//!
//! Needs `node` on PATH.

use std::process::Command;

use nest_ultrafast_runtime::{
    js::{Object, Value},
    listen_port,
};

/// Each value as JavaScript writes it, and as the runtime holds it.
fn cases() -> Vec<(&'static str, Value)> {
    let n = Value::Number;
    let s = Value::str;
    vec![
        ("undefined", Value::Undefined),
        ("null", Value::Null),
        ("0", n(0.0)),
        ("-0", n(-0.0)),
        ("51234", n(51234.0)),
        ("65535", n(65535.0)),
        ("65536", n(65536.0)),
        ("-1", n(-1.0)),
        ("3.5", n(3.5)),
        ("NaN", n(f64::NAN)),
        ("Infinity", n(f64::INFINITY)),
        ("'51235'", s("51235")),
        ("' 51236 '", s(" 51236 ")),
        ("'0'", s("0")),
        ("'-0'", s("-0")),
        ("'0x1F90'", s("0x1F90")),
        ("'1e4'", s("1e4")),
        ("'\\n7\\t'", s("\n7\t")),
        ("'00080'", s("00080")),
        ("'65536'", s("65536")),
        ("'3.5'", s("3.5")),
        ("''", s("")),
        ("' '", s(" ")),
        ("'\\u00a0'", s("\u{a0}")),
        ("'\\ufeff'", s("\u{feff}")),
        ("'abc'", s("abc")),
        ("'-1'", s("-1")),
        ("'12abc'", s("12abc")),
        ("'Infinity'", s("Infinity")),
        ("true", Value::Bool(true)),
        ("false", Value::Bool(false)),
        ("[1]", Value::array(vec![n(1.0)])),
        ("({})", Value::from_object(Object::new())),
    ]
}

const SCRIPT: &str = r#"
const net = require('net');
const out = [];
for (const value of VALUES) {
  const server = net.createServer();
  let result;
  server._listen2 = function (address, port) {
    result = port === -1 ? 'pipe' : `port ${port}`;
  };
  try {
    server.listen(value);
  } catch (error) {
    result = error.name;
  }
  out.push(result);
}
process.stdout.write(JSON.stringify(out));
"#;

/// What the runtime decides, in the words the script prints.
fn ours(value: &Value) -> String {
    match listen_port(value) {
        Ok(port) => format!("port {port}"),
        Err(message) if message.contains("Unix socket") => "pipe".to_owned(),
        Err(message) => message.split(' ').next().unwrap_or_default().to_owned(),
    }
}

#[test]
fn ports_are_read_as_node_listen_reads_them() {
    let cases = cases();
    let values: Vec<&str> = cases.iter().map(|(js, _)| *js).collect();
    let script = SCRIPT.replace("VALUES", &format!("[{}]", values.join(", ")));
    let output = Command::new("node")
        .arg("-e")
        .arg(&script)
        .output()
        .expect("run node");
    assert!(output.status.success(), "node failed");
    let node: Vec<String> = serde_json::from_slice(&output.stdout).expect("node prints JSON");
    assert_eq!(node.len(), cases.len());
    for ((js, value), expected) in cases.iter().zip(&node) {
        assert_eq!(&ours(value), expected, "listen({js})");
    }
}
