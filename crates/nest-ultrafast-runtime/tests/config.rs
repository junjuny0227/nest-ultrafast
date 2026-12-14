//! What `@nestjs/config` 12.1.1 runs on, checked against a real Node.js process and
//! the packages it installs: dotenv 18.0.3's `parse` (the env file parser) and
//! es-toolkit's `toPath` (`ConfigService#get`'s property paths). Needs `node` on PATH
//! and `npm install` at the repository root.

use std::{
    io::Write,
    path::PathBuf,
    process::{Command, Stdio},
};

use nest_ultrafast_runtime::packages::config::{dotenv, to_path};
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

/// `@nestjs/config`'s own dependencies, resolved from it as Node loads them.
const PRELUDE: &str = r#"
const input = JSON.parse(require('fs').readFileSync(0, 'utf8'));
const out = (v) => process.stdout.write(JSON.stringify(v));
const configRequire = require('module').createRequire(require.resolve('@nestjs/config/package.json'));
"#;

/// Lines made of the pieces that matter to dotenv's expression: names, `export`,
/// separators, quotes (closed, open, escaped), comments, blank lines and white space.
fn generated_files() -> Vec<String> {
    let lines = [
        "A=1",
        "export B = two words  ",
        "  export   C=x",
        "D='single # kept'",
        "E=\"x\\ny\\rz\"",
        "F=`back'\"`",
        "G=v # comment",
        "H=v#tight",
        "I=",
        "J=\"\"",
        "K: colon",
        "L : no",
        "M=\"open",
        "N='open",
        "O=\"esc \\\"q\\\"\"",
        "P='a' tail",
        "Q",
        "=lonely",
        "# comment",
        "",
        "   ",
        "R.s-t=dotted",
        "U=a=b",
        "V=\"",
        "W='multi",
        "line'",
        "X=\t tab",
        "Y=\u{a0}nbsp\u{a0}",
        "export=1",
        "Z=é✓",
    ];
    let mut files = Vec::new();
    for a in lines {
        for b in lines {
            files.push(format!("{a}\n{b}\n"));
            files.push(format!("{a}\r\n{b}"));
        }
    }
    for (i, a) in lines.iter().enumerate() {
        let b = lines[(i * 7 + 3) % lines.len()];
        let c = lines[(i * 11 + 5) % lines.len()];
        files.push(format!("{a}\n{b}\n{c}\n"));
        files.push(format!("\u{feff}{a}\r{b}\r{c}"));
    }
    files.push(lines.join("\n"));
    files
}

#[test]
fn dotenv_parse_is_dotenvs() {
    let files = generated_files();
    let expected = node(
        &format!(
            "{PRELUDE}const dotenv = configRequire('dotenv');
             out(input.map((text) => Object.entries(dotenv.parse(Buffer.from(text))).sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0))));"
        ),
        &json!(files),
    );
    let mut failures = Vec::new();
    for (i, text) in files.iter().enumerate() {
        let mut parsed = dotenv::parse(text.as_bytes());
        parsed.sort();
        let actual: Json = parsed.into_iter().map(|(k, v)| json!([k, v])).collect();
        if actual != expected[i] {
            failures.push(format!("{text:?}: node {}, ours {actual}", expected[i]));
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {} differ:\n{}",
        failures.len(),
        files.len(),
        failures.join("\n")
    );
}

#[test]
fn to_path_is_es_toolkits() {
    let pieces = [
        "", "a", ".", "[", "]", "0", "1.5", "\"", "'", "\\", "b.c", "-1",
    ];
    let mut keys = Vec::new();
    for a in pieces {
        for b in pieces {
            for c in pieces {
                keys.push(format!("{a}{b}{c}"));
            }
        }
    }
    let expected = node(
        &format!(
            "{PRELUDE}const toPath = configRequire('es-toolkit/compat/toPath');
             out(input.map((key) => (toPath.default ?? toPath)(key)));"
        ),
        &json!(keys),
    );
    for (i, key) in keys.iter().enumerate() {
        let actual: Vec<String> = to_path(&key.encode_utf16().collect::<Vec<_>>())
            .iter()
            .map(|s| s.to_string_lossy())
            .collect();
        assert_eq!(json!(actual), expected[i], "toPath({key:?})");
    }
}
