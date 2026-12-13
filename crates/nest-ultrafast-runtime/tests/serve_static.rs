//! The Node and npm package semantics behind `@nestjs/serve-static`
//! (`nest_ultrafast_runtime::js::{path, date}`, serve-static's MIME table and
//! `range-parser`), checked against a real Node.js process and the packages Express
//! installs. Needs `node` on PATH and `npm install` at the repository root.

use std::{
    io::Write,
    path::PathBuf,
    process::{Command, Stdio},
};

use nest_ultrafast_runtime::{
    js::{date, path},
    packages::serve_static::{self, send},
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

const PRELUDE: &str = r#"
const input = JSON.parse(require('fs').readFileSync(0, 'utf8'));
const out = (v) => process.stdout.write(JSON.stringify(v));
const sendRequire = require('module').createRequire(require.resolve('send'));
"#;

/// Paths made of the pieces that matter to `normalize`: slashes, dots, names.
fn generated_paths() -> Vec<String> {
    let pieces = ["", "/", "//", ".", "..", "a", "b.c", ".d", "...", "e."];
    let mut paths = Vec::new();
    for a in pieces {
        for b in pieces {
            for c in pieces {
                paths.push(format!("{a}{}{b}/{c}", if a.is_empty() { "" } else { "/" }));
                paths.push(format!("{a}{b}{c}"));
            }
        }
    }
    paths.sort();
    paths.dedup();
    paths
}

#[test]
fn node_path_functions() {
    let paths = generated_paths();
    let expected = node(
        &format!(
            "{PRELUDE} const p = require('path').posix; out(input.map((s) => [p.normalize(s), p.extname(s), p.dirname(s), p.join('/root', s), p.resolve('/cwd', s)]));"
        ),
        &json!(paths),
    );
    for (input, expected) in paths.iter().zip(expected.as_array().unwrap()) {
        let actual = json!([
            path::normalize(input),
            path::extname(input),
            path::dirname(input),
            path::join(&["/root", input]),
            path::resolve("/cwd", &[input]),
        ]);
        assert_eq!(&actual, expected, "path functions of {input:?}");
    }
}

#[test]
fn utc_strings_and_http_dates() {
    let times: Vec<f64> = (0..400)
        .map(|i| (i as f64) * 7_919_993_171.0 - 400_000_000_000.0)
        .chain([0.0, -1.0, 951_782_400_000.0, 4_102_444_800_000.0])
        .collect();
    let expected = node(
        &format!("{PRELUDE} out(input.map((t) => new Date(t).toUTCString()));"),
        &json!(times),
    );
    let strings: Vec<String> = times.iter().map(|&t| date::utc_string(t)).collect();
    assert_eq!(json!(strings), expected);

    // Every date this module reads, it reads as V8 does.
    let mut texts: Vec<String> = strings.clone();
    texts.extend(
        [
            "12 dec 2026 01:49 utc",
            "Thu, 01 Jan 2099 00:00:00 GMT",
            "1970-01-02",
            "2026-12-12T01:35:44Z",
            "2026-12-12T01:35:44.123Z",
            "monday, 02 Feb 2026 10:00:00 gmt",
            "garbage",
            "",
        ]
        .map(String::from),
    );
    let parsed = node(
        &format!(
            "{PRELUDE} out(input.map((s) => {{ const t = Date.parse(s); return Number.isNaN(t) ? null : t; }}));"
        ),
        &json!(texts),
    );
    for (text, expected) in texts.iter().zip(parsed.as_array().unwrap()) {
        match date::parse(text) {
            date::DateParse::Time(time) => assert_eq!(Some(time), expected.as_f64(), "{text:?}"),
            date::DateParse::Invalid => assert!(expected.is_null(), "{text:?}"),
            date::DateParse::Unsupported => panic!("{text:?} should be read"),
        }
    }
}

#[test]
fn mime_table_matches_the_installed_mime_types() {
    let expected = node(
        &format!(
            "{PRELUDE} const mime = sendRequire('mime-types'); out(Object.keys(mime.types).concat(['', 'HTML', 'Svg', 'nope']).map((e) => [e, mime.contentType('.' + e) || 'application/octet-stream']));"
        ),
        &json!(null),
    );
    for pair in expected.as_array().unwrap() {
        let ext = pair[0].as_str().unwrap();
        let ext = if ext.is_empty() {
            String::new()
        } else {
            format!(".{ext}")
        };
        assert_eq!(
            serve_static::content_type(&ext),
            pair[1].as_str().unwrap(),
            "{ext:?}"
        );
    }
}

#[test]
fn ranges_like_range_parser() {
    let mut headers = vec![
        "bytes=0-9".to_owned(),
        "bytes=-10".to_owned(),
        "bytes= 5 - 7 ".to_owned(),
        "bytes=0-4,3-9,20-30,12-11".to_owned(),
        "bytes=50-60,0-4,5-9".to_owned(),
        "bytes=1-1,0-0".to_owned(),
        "bytes=x".to_owned(),
        "items=0-1".to_owned(),
        "bytes=-".to_owned(),
        "bytes=9999999999999999999-".to_owned(),
    ];
    for a in ["", "0", "3", "99", "100", "250", "-1"] {
        for b in ["", "0", "5", "99", "100", "1e2"] {
            headers.push(format!("bytes={a}-{b}"));
        }
    }
    for size in [0.0, 1.0, 100.0] {
        let expected = node(
            &format!(
                "{PRELUDE} const parse = sendRequire('range-parser'); out(input.headers.map((h) => {{ const r = parse(input.size, h, {{ combine: true }}); return typeof r === 'number' ? r : r.map((x) => [x.start, x.end]); }}));"
            ),
            &json!({ "size": size, "headers": headers }),
        );
        for (header, expected) in headers.iter().zip(expected.as_array().unwrap()) {
            let actual = match send::parse_range(size, header) {
                send::Ranges::Malformed => json!(-2),
                send::Ranges::Unsatisfiable => json!(-1),
                send::Ranges::Some(ranges) => json!(ranges),
            };
            assert_eq!(&actual, expected, "{header:?} of {size} bytes");
        }
    }
}
