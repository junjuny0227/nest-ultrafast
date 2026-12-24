//! content-type 1.0.5 (`content_type_105`, what express 5.2.1's `res.send()` formats a
//! Content-Type with) checked against the real package in a Node.js process on generated
//! headers: `setCharset(type, 'utf-8')` as express 5.2.1's `lib/utils.js` writes it (the
//! formatted type, or the `TypeError` text), `parse` alone (type and parameters), and
//! `format` of generated objects (invalid names and values among them).
//!
//! The repository installs express 5.3.0, whose content-type is 2.x, so the test fetches
//! content-type 1.0.5 itself: `npm pack content-type@1.0.5` into `CARGO_TARGET_TMPDIR`
//! (once; npm's cache answers later runs), or the package directory named by
//! `NEST_ULTRAFAST_CONTENT_TYPE_105`. Needs `node` and `npm` on PATH.

use std::{
    io::Write,
    path::PathBuf,
    process::{Command, Stdio},
};

use nest_ultrafast_runtime::{
    content_type_105::{ContentType, format, parse, set_charset},
    js::JsString,
};
use serde_json::{Value as Json, json};

const VERSION: &str = "1.0.5";

/// The directory of content-type 1.0.5's package (`index.js`, `package.json`).
fn package() -> PathBuf {
    if let Some(dir) = std::env::var_os("NEST_ULTRAFAST_CONTENT_TYPE_105") {
        return PathBuf::from(dir);
    }
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("content-type-1.0.5");
    let dir = root.join("package");
    // Both files: CI's cache of `target/` restores the directory without some of its files.
    let complete = || dir.join("index.js").exists() && dir.join("package.json").exists();
    if !complete() {
        // A fresh directory per process, renamed into place: a parallel run of this test
        // in another process never sees a half-extracted package.
        let work = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("content-type-1.0.5.{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&work);
        std::fs::create_dir_all(&work).unwrap();
        let packed = Command::new("npm")
            .args(["pack", &format!("content-type@{VERSION}"), "--silent"])
            .current_dir(&work)
            .stderr(Stdio::inherit())
            .output()
            .expect("run npm");
        assert!(
            packed.status.success(),
            "npm pack content-type@{VERSION} failed"
        );
        let tarball = work.join(format!("content-type-{VERSION}.tgz"));
        let extracted = Command::new("tar")
            .arg("xzf")
            .arg(&tarball)
            .current_dir(&work)
            .status()
            .expect("run tar");
        assert!(extracted.success(), "tar xzf {tarball:?} failed");
        if std::fs::rename(&work, &root).is_err() && !complete() {
            // What is there is no whole package: replace it.
            let _ = std::fs::remove_dir_all(&root);
            let _ = std::fs::rename(&work, &root);
        }
        // Still there when another process put its own in place first.
        let _ = std::fs::remove_dir_all(&work);
    }
    let manifest: Json =
        serde_json::from_str(&std::fs::read_to_string(dir.join("package.json")).unwrap()).unwrap();
    assert_eq!(manifest["name"], "content-type");
    assert_eq!(
        manifest["version"], VERSION,
        "the oracle must be content-type {VERSION}"
    );
    dir
}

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

const SCRIPT: &str = r#"
const input = JSON.parse(require('fs').readFileSync(0, 'utf8'));
const contentType = require(input.package);
const str = (u) => String.fromCharCode(...u);
const units = (s) => Array.from({ length: s.length }, (_, i) => s.charCodeAt(i));
// express 5.2.1 lib/utils.js
const setCharset = (type, charset) => {
  if (!type || !charset) return type;
  const parsed = contentType.parse(type);
  parsed.parameters.charset = charset;
  return contentType.format(parsed);
};
const attempt = (f) => { try { return { ok: f() }; } catch (e) { return { err: String(e) }; } };
const headers = input.headers.map((h) => {
  const s = str(h);
  return [
    attempt(() => units(setCharset(s, 'utf-8'))),
    attempt(() => {
      const p = contentType.parse(s);
      return [units(p.type), Object.keys(p.parameters).sort().map((k) => [units(k), units(p.parameters[k])])];
    }),
  ];
});
const formats = input.objects.map(([type, entries]) => {
  const parameters = Object.create(null);
  for (const [k, v] of entries) parameters[str(k)] = str(v);
  return attempt(() => units(contentType.format({ type: str(type), parameters })));
});
process.stdout.write(JSON.stringify({ headers, formats }));
"#;

fn units(text: &str) -> Json {
    json!(JsString::from(text).units())
}

/// The port's answer in the oracle's shape.
fn ours<T>(
    result: Result<T, nest_ultrafast_runtime::content_type_105::TypeError>,
    ok: impl FnOnce(T) -> Json,
) -> Json {
    match result {
        Ok(value) => json!({ "ok": ok(value) }),
        Err(error) => json!({ "err": format!("TypeError: {}", error.0) }),
    }
}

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

const TYPES: &[&str] = &[
    "text/plain",
    "Text/HTML",
    "application/json",
    "text/csv",
    "application/vnd.api+json",
    "a/b",
    "*/*",
    "x-!#$%&'*+.^_`|~/y",
    "text",
    "text/",
    "/plain",
    "te xt/plain",
    "text/pl@in",
    "text/plain/x",
    "",
    " ",
    "\t",
    "\u{a0}",
    "\u{feff}",
    "\u{2028}",
    "\n",
    "é/x",
    "x/é",
    "✓/x",
];

const PIECES: &[&str] = &[
    ";",
    "; ",
    ";  ",
    " ",
    "  ",
    "\t",
    "\u{0b}",
    "a",
    "A",
    "charset",
    "Charset",
    "CHARSET",
    "header",
    "q",
    "1",
    "10",
    "2",
    "__proto__",
    "constructor",
    "=",
    " = ",
    "==",
    "b",
    "B",
    "b?c",
    "?",
    "x;y",
    ",",
    "/",
    "\"",
    "\"x y\"",
    "\"a\\\"b\"",
    "\"\\\\\"",
    "\"\t\"",
    "\"\u{0b}\"",
    "\"\\\u{7f}\"",
    "\"\\\t\"",
    "\"\\\u{0b}\"",
    "\"é\"",
    "\"✓\"",
    "\"\"",
    "\"\\",
    "utf-8",
    "UTF-8",
    "latin1",
    "\u{7f}",
    "é",
    "ÿ",
    "✓",
    "\u{a0}",
    "\n",
    "\r",
    "present",
];

const KEYS: &[&str] = &[
    "a",
    "b",
    "charset",
    "header",
    "1",
    "10",
    "2",
    "__proto__",
    "Z",
    "a b",
    "",
    "é",
    "x=y",
    "q",
];

const VALUES: &[&str] = &[
    "", "x", "utf-8", "x y", "a\"b", "a\\b", "\t", "\u{0b}", "\u{7f}", "é", "ÿ", "✓", "?", ";",
    "=", " ",
];

#[test]
fn content_type_105_answers_like_the_package() {
    let mut rng = Rng(0x2545_f491_4f6c_dd1d);
    let mut headers: Vec<String> = vec![
        "text/plain; a=b?c".into(),
        "text/csv; header=present".into(),
        "Text/Plain; Charset=latin1; a=b".into(),
        "text/plain; a=\"b?c\"".into(),
        "text/plain;a=b".into(),
        "text/plain ; a=b".into(),
        "text/plain; a=b; a=c".into(),
        "text/plain; charset=\"latin1\"".into(),
        "text/plain; a=\"\t\"".into(),
        "text/plain; a=\"\\\t\"".into(),
        "".into(),
    ];
    for kind in TYPES {
        headers.push((*kind).to_owned());
        headers.push(format!("  {kind}  "));
        headers.push(format!("{kind}; a=b"));
    }
    // Free mixtures of pieces after a type.
    for _ in 0..4000 {
        let mut header = rng.pick(TYPES).to_owned();
        for _ in 0..rng.next() % 9 {
            header.push_str(rng.pick(PIECES));
        }
        headers.push(header);
    }
    // Well-formed-looking parameter lists, with spacing and values drawn from the pieces.
    let spaces = ["", " ", "  ", "\t"];
    for _ in 0..4000 {
        let mut header = rng.pick(&TYPES[..8]).to_owned();
        for _ in 0..1 + rng.next() % 4 {
            let value = rng.pick(VALUES);
            let value = rng.pick(&[
                value,
                "token",
                "\"q v\"",
                "\"q\\\"v\"",
                "\"\\é\"",
                "\"é\"",
                "\"a\tb\"",
                "\"\\\t\"",
            ]);
            header.push_str(&format!(
                ";{}{}{}={}{}{}",
                rng.pick(&spaces),
                rng.pick(KEYS),
                rng.pick(&spaces),
                rng.pick(&spaces),
                value,
                rng.pick(&spaces),
            ));
        }
        headers.push(header);
    }
    // Lists the regular expressions accept, where only the order of the output differs
    // from content-type 2.x.
    for _ in 0..3000 {
        let mut header = rng.pick(&TYPES[..8]).to_owned();
        for _ in 0..1 + rng.next() % 4 {
            header.push_str(&format!(
                ";{}{}{}={}{}",
                rng.pick(&["", " ", "  "]),
                rng.pick(&[
                    "a",
                    "b",
                    "charset",
                    "Header",
                    "q",
                    "1",
                    "10",
                    "__proto__",
                    "Z"
                ]),
                rng.pick(&["", " "]),
                rng.pick(&["", " "]),
                rng.pick(&["x", "utf-8", "\"x y\"", "\"a\\\"b\"", "\"\"", "\"é\""]),
            ));
        }
        headers.push(header);
    }
    let mut objects: Vec<(String, Vec<(String, String)>)> = vec![
        ("text/plain".into(), vec![]),
        ("".into(), vec![]),
        ("text".into(), vec![("a".into(), "b".into())]),
    ];
    for _ in 0..2000 {
        let kind = rng.pick(TYPES).to_owned();
        let entries = (0..rng.next() % 5)
            .map(|_| (rng.pick(KEYS).to_owned(), rng.pick(VALUES).to_owned()))
            .collect();
        objects.push((kind, entries));
    }

    let package = package();
    let input = json!({
        "package": package.join("index.js"),
        "headers": headers.iter().map(|h| units(h)).collect::<Vec<_>>(),
        "objects": objects
            .iter()
            .map(|(kind, entries)| json!([
                units(kind),
                entries.iter().map(|(k, v)| json!([units(k), units(v)])).collect::<Vec<_>>(),
            ]))
            .collect::<Vec<_>>(),
    });
    let expected = node(SCRIPT, &input);

    let mut threw = 0;
    let mut reordered = 0;
    for (index, header) in headers.iter().enumerate() {
        let charset = ours(set_charset(header, "utf-8"), |s| units(&s));
        let parsed = ours(parse(header), |p| {
            let mut params = p.parameters.clone();
            params.sort_by(|a, b| a.0.encode_utf16().cmp(b.0.encode_utf16()));
            json!([
                units(&p.kind),
                params
                    .iter()
                    .map(|(k, v)| json!([units(k), units(v)]))
                    .collect::<Vec<_>>(),
            ])
        });
        assert_eq!(
            json!([charset, parsed]),
            expected["headers"][index],
            "header {header:?}"
        );
        match set_charset(header, "utf-8") {
            Err(_) => threw += 1,
            // `charset` before another parameter: content-type 2.x would put it last.
            Ok(formatted) if !formatted.ends_with("charset=utf-8") => reordered += 1,
            Ok(_) => {}
        }
    }
    for (index, (kind, entries)) in objects.iter().enumerate() {
        let mut object = ContentType {
            kind: kind.clone(),
            parameters: Vec::new(),
        };
        for (key, value) in entries {
            object.set(key, value);
        }
        assert_eq!(
            ours(format(&object), |s| units(&s)),
            expected["formats"][index],
            "format {kind:?} {entries:?}"
        );
    }
    // The generator reaches both the throws and the reordering it is about.
    assert!(
        threw > 1000 && reordered > 1000,
        "threw {threw}, reordered {reordered}"
    );
}
