//! busboy 1.6.0, multer 2.5.0 and @nestjs/platform-express's multer support
//! (`packages::multer`) checked against the real packages in a Node.js process.
//!
//! - busboy's character tables, read from its source;
//! - busboy's events on generated `multipart/form-data` bodies, well-formed and
//!   malformed (header blocks, boundaries, folding, charsets, extended parameters,
//!   limits, truncation, preambles and epilogues), each written to busboy in one chunk
//!   after its own `"\r\n"`, as Node's busboy gets a body that arrives in one read;
//! - multer's middleware through Nest's `mergeMulterOptions`, `applyDefaultLimits`,
//!   `runMulter` and `rejectPrototypePoisoning` of the installed
//!   `@nestjs/platform-express`: `req.body`, `req.file`, `req.files`, or the exception
//!   (status and response) and the requests that never finish.
//!
//! Needs `node` on PATH and the repository's `node_modules` (busboy, multer,
//! @nestjs/platform-express). `NEST_ULTRAFAST_MULTER_ORACLE` may name another
//! `@nestjs/platform-express` directory, with `NEST_ULTRAFAST_MULTER_RELEASE` its release
//! (`12.5.0`): how the other releases were compared.

use std::{
    io::Write,
    process::{Command, Stdio},
};

use base64::Engine;
use nest_ultrafast_runtime::{
    Thrown, Value,
    js::{JsString, number},
    packages::multer::{self, Accept, Given, Limit, Release, busboy},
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

fn b64(bytes: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

fn units(text: &JsString) -> Json {
    json!(text.units())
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

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    fn chance(&mut self, percent: u64) -> bool {
        self.next() % 100 < percent
    }

    fn pick<T: Clone>(&mut self, items: &[T]) -> T {
        items[self.below(items.len())].clone()
    }
}

const COMMON: &str = r#"
const repo = require('path').resolve(process.cwd(), '../..');
const input = JSON.parse(require('fs').readFileSync(0, 'utf8'));
const str = (u) => { let s = ''; for (let i = 0; i < u.length; i += 4096) s += String.fromCharCode(...u.slice(i, i + 4096)); return s; };
const units = (s) => Array.from({ length: s.length }, (_, i) => s.charCodeAt(i));
const enc = (v) => v === undefined ? { u: 1 } : v === null ? null : typeof v === 'boolean' ? v
  : typeof v === 'number' ? { n: String(v) } : typeof v === 'string' ? { s: units(v) }
  : Buffer.isBuffer(v) ? { b: v.toString('base64') }
  : Array.isArray(v) ? { a: Array.from(v, enc) }
  : { o: Object.keys(v).map((k) => [units(k), enc(v[k])]), null: Object.getPrototypeOf(v) === null };
const ticks = (n) => new Promise((resolve) => { const step = (i) => i === 0 ? resolve() : setImmediate(() => step(i - 1)); step(n); });
"#;

// ---------------------------------------------------------------------------------------
// busboy

const BUSBOY: &str = r#"
const Busboy = require(repo + '/node_modules/busboy');
const src = require('fs').readFileSync(repo + '/node_modules/busboy/lib/utils.js', 'utf8')
  + require('fs').readFileSync(repo + '/node_modules/busboy/lib/types/multipart.js', 'utf8');
const tables = {};
for (const name of ['TOKEN', 'QDTEXT', 'FIELD_VCHAR', 'CHARSET', 'EXTENDED_VALUE']) {
  const found = [...src.matchAll(new RegExp('const ' + name + ' = (\\[[^\\]]*\\]);', 'g'))].map((m) => JSON.stringify(eval(m[1])));
  tables[name] = found;
}
(async () => {
  const out = [];
  for (const c of input.cases) {
    const cfg = { headers: { 'content-type': str(c.ct) }, limits: {} };
    for (const [k, v] of Object.entries(c.limits)) cfg.limits[k] = Number(v);
    if (c.preservePath) cfg.preservePath = true;
    if (c.defParamCharset !== null) cfg.defParamCharset = c.defParamCharset;
    if (c.defCharset !== null) cfg.defCharset = c.defCharset;
    let bb;
    try { bb = Busboy(cfg); } catch (e) { out.push({ throws: e.message }); continue; }
    const events = []; const files = []; let finish = null; let closed = false;
    bb.on('field', (n, v, i) => events.push(['field', n === undefined ? null : units(n), v === undefined ? null : units(v), i.valueTruncated, units(i.encoding), units(i.mimeType)]));
    bb.on('file', (n, s, i) => {
      const index = files.length; const f = { data: [], status: 'open' }; files.push(f);
      events.push(['file', index, n === undefined ? null : units(n), i.filename === undefined ? null : units(i.filename), units(i.encoding), units(i.mimeType)]);
      s.on('data', (d) => f.data.push(d));
      s.on('limit', () => events.push(['limit', index]));
      s.on('end', () => { f.status = 'end'; });
      s.on('error', (e) => { f.status = 'error:' + e.message; });
    });
    for (const name of ['filesLimit', 'fieldsLimit', 'partsLimit']) bb.on(name, () => events.push([name]));
    let ended = false;
    bb.on('error', (e) => { if (ended) finish = 'error:' + e.message; else events.push(['error', e.message]); });
    bb.on('close', () => { closed = true; });
    bb.end(Buffer.from(c.body, 'base64'));
    ended = true;
    await ticks(6);
    if (!closed) finish = 'hang';
    else if (finish === null) finish = 'closed';
    out.push({ events, files: files.map((f) => [Buffer.concat(f.data).toString('base64'), f.status]), finish });
  }
  process.stdout.write(JSON.stringify({ tables, out }));
})();
"#;

struct BusboyCase {
    content_type: JsString,
    body: Vec<u8>,
    limits: Vec<(&'static str, f64)>,
    preserve_path: bool,
    def_param_charset: Option<&'static str>,
    def_charset: Option<&'static str>,
}

fn ours_busboy(case: &BusboyCase) -> Json {
    let mut limits = busboy::Limits::default();
    for (key, value) in &case.limits {
        match *key {
            "fieldSize" => limits.field_size = *value,
            "fileSize" => limits.file_size = *value,
            "files" => limits.files = *value,
            "fields" => limits.fields = *value,
            "parts" => limits.parts = *value,
            _ => unreachable!(),
        }
    }
    let config = busboy::Config {
        limits,
        def_param_charset: case.def_param_charset.map(JsString::from),
        def_charset: case.def_charset.map(JsString::from),
        preserve_path: case.preserve_path,
    };
    let parsed = match busboy::parse(&case.content_type, &case.body, &config) {
        Ok(parsed) => parsed,
        Err(refused) => {
            return json!({ "throws": refused.message(&case.content_type).to_string_lossy() });
        }
    };
    let opt = |s: &Option<JsString>| s.as_ref().map_or(Json::Null, units);
    let mut events = Vec::new();
    let mut ended = vec![false; parsed.files.len()];
    for event in &parsed.events {
        match event {
            busboy::Event::Field {
                name,
                value,
                value_truncated,
                encoding,
                mime_type,
            } => events.push(json!([
                "field",
                opt(name),
                opt(value),
                value_truncated,
                units(encoding),
                units(mime_type)
            ])),
            busboy::Event::File {
                index,
                name,
                filename,
                encoding,
                mime_type,
            } => events.push(json!([
                "file",
                index,
                opt(name),
                opt(filename),
                units(encoding),
                units(mime_type)
            ])),
            busboy::Event::FileLimit { index } => events.push(json!(["limit", index])),
            busboy::Event::FileEnd { index } => ended[*index] = true,
            busboy::Event::FilesLimit => events.push(json!(["filesLimit"])),
            busboy::Event::FieldsLimit => events.push(json!(["fieldsLimit"])),
            busboy::Event::PartsLimit => events.push(json!(["partsLimit"])),
            busboy::Event::Error(message) => events.push(json!(["error", message])),
        }
    }
    let finish = match &parsed.finish {
        busboy::Finish::Closed => "closed".to_owned(),
        busboy::Finish::Failed(message) => format!("error:{message}"),
        busboy::Finish::Hangs => "hang".to_owned(),
    };
    let files: Vec<Json> = parsed
        .files
        .iter()
        .enumerate()
        .map(|(i, data)| {
            let status = if ended[i] {
                "end".to_owned()
            } else if let busboy::Finish::Failed(message) = &parsed.finish {
                format!("error:{message}")
            } else {
                "open".to_owned()
            };
            json!([b64(data), status])
        })
        .collect();
    json!({ "events": events, "files": files, "finish": finish })
}

/// One part of a generated body, as text the generator glues together.
fn part(rng: &mut Rng, boundary: &[u8]) -> Vec<u8> {
    let dispositions: &[&[u8]] = &[
        b"Content-Disposition: form-data; name=\"a\"",
        b"Content-Disposition: form-data; name=\"b[]\"",
        b"Content-Disposition: form-data; name=a",
        b"Content-Disposition: form-data; name=\"\"",
        b"Content-Disposition: form-data",
        b"Content-Disposition: FORM-DATA; NAME=\"Up\"",
        b"Content-Disposition: attachment; name=\"a\"",
        b"Content-Disposition: form-data; name=\"f\"; filename=\"x.txt\"",
        b"Content-Disposition: form-data; name=\"f\"; filename=\"dir/sub\\\\x.txt\"",
        b"Content-Disposition: form-data; name=\"f\"; filename=\"..\"",
        b"Content-Disposition: form-data; name=\"f\"; filename=\"\"",
        b"Content-Disposition: form-data; name=\"f\"; filename=\"a\\\"b\\\\c\\d\"",
        b"Content-Disposition: form-data; name=\"f\"; filename*=utf-8''%E2%9C%93%20ok.txt",
        b"Content-Disposition: form-data; name=\"f\"; filename*=UTF-8'en'%C3%A9",
        b"Content-Disposition: form-data; name=\"f\"; filename*=iso-8859-1''%E9t%E9",
        b"Content-Disposition: form-data; name=\"f\"; filename*=x-unknown''abc",
        b"Content-Disposition: form-data; name=\"f\"; filename*=utf-8''%zz",
        b"Content-Disposition: form-data; name=\"f\"; filename*=utf-8''a%00b",
        b"Content-Disposition: form-data; name=\"f\"; filename=\"\xe9\xe8.bin\"; filename*=utf-8''w.bin",
        b"Content-Disposition: form-data; name*=utf-8''n%C3%A4me",
        b"Content-Disposition: form-data; name=\"\xc3\xa9t\xc3\xa9\"",
        b"Content-Disposition: form-data; name=\"a\"; name=\"b\"",
        b"Content-Disposition: form-data ; name=\"a\"",
        b"Content-Disposition: form-data; name=a b",
        b"Content-Disposition: form-data; name=",
        b"Content-Disposition: form-data; name=\"unterminated",
        b"Content-Disposition: form-data;name=x;filename=y",
        b"Content-Disposition: form-data; \tname=\"tab\"",
        b"Content-Disposition:form-data; name=\"nospace\"",
        b"content-disposition: form-data; name=\"lower\"",
        b"Content-Disposition: form-data; name=\"%22quoted%0A\"",
    ];
    let extras: &[&[u8]] = &[
        b"Content-Type: text/plain",
        b"Content-Type: text/plain; charset=utf-8",
        b"Content-Type: text/plain; charset=\"latin1\"",
        b"Content-Type: text/plain; charset=UTF-16LE",
        b"Content-Type: text/plain; charset=ucs2",
        b"Content-Type: text/plain; charset=base64",
        b"Content-Type: text/plain; charset=iso-8859-2",
        b"Content-Type: text/plain; charset=US-ASCII",
        b"Content-Type: application/octet-stream",
        b"Content-Type: Application/Octet-Stream; x=1",
        b"Content-Type: image/png",
        b"Content-Type: bogus",
        b"Content-Type: text/plain;\r\n charset=latin1",
        b"Content-Transfer-Encoding: BASE64",
        b"Content-Transfer-Encoding: \xc0bc",
        b"X-Custom: value\twith tab",
        b"X-Folded: one\r\n\ttwo",
        b"Bad Header: x",
        b": empty name",
        b"X-Ctl: a\x01b",
        b"NoColon",
        b"X-Long: aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
    ];
    let contents: &[&[u8]] = &[
        b"",
        b"hello",
        b"h\xc3\xa9llo \xe2\x9c\x93",
        b"\xff\xfe\x80",
        b"h\x00i\x00",
        b"line1\r\nline2",
        b"\r\n-",
        b"\r\n--",
        b"--",
        b"-",
        b"\r",
        b"\n",
        b"\x00\x01\x02",
        b"aGVsbG8=",
        b"0123456789012345678901234567890123456789",
    ];
    let mut out = Vec::new();
    let line_end: &[u8] = if rng.chance(4) { b"\n" } else { b"\r\n" };
    out.extend_from_slice(b"--");
    out.extend_from_slice(boundary);
    out.extend_from_slice(rng.pick(&[
        b"\r\n" as &[u8],
        b"\r\n",
        b"\r\n",
        b"\r\n",
        b"\n",
        b"-",
        b" \r\n",
        b"\rx",
        b"",
    ]));
    if rng.chance(92) {
        out.extend_from_slice(rng.pick(dispositions));
        out.extend_from_slice(line_end);
    }
    for _ in 0..rng.below(3) {
        out.extend_from_slice(rng.pick(extras));
        out.extend_from_slice(line_end);
    }
    out.extend_from_slice(if rng.chance(95) { b"\r\n" } else { b"\n" });
    for _ in 0..1 + rng.below(3) {
        out.extend_from_slice(rng.pick(contents));
    }
    if rng.chance(10) {
        out.extend_from_slice(b"\r\n--");
        out.extend_from_slice(&boundary[..boundary.len().saturating_sub(1)]);
    }
    out.extend_from_slice(b"\r\n");
    out
}

fn busboy_body(rng: &mut Rng, boundary: &[u8]) -> Vec<u8> {
    let mut body = Vec::new();
    if rng.chance(15) {
        body.extend_from_slice(rng.pick(&[
            b"preamble\r\n" as &[u8],
            b"\r\n",
            b"x",
            b"--",
            b"\r\n--",
        ]));
    }
    for _ in 0..rng.below(5) {
        body.extend(part(rng, boundary));
    }
    if rng.chance(85) {
        body.extend_from_slice(b"--");
        body.extend_from_slice(boundary);
        body.extend_from_slice(rng.pick(&[
            b"--" as &[u8],
            b"--",
            b"--\r\n",
            b"--\r\nepilogue",
            b"-",
            b"\r\n",
        ]));
        if rng.chance(8) {
            // Parts after the closing delimiter, in the same chunk.
            body.extend(part(rng, boundary));
            if rng.chance(50) {
                body.extend_from_slice(b"--");
                body.extend_from_slice(boundary);
                body.extend_from_slice(b"--");
            }
        }
    }
    if rng.chance(12) && !body.is_empty() {
        let at = rng.below(body.len());
        body.truncate(at);
    }
    if rng.chance(8) && !body.is_empty() {
        for _ in 0..1 + rng.below(3) {
            let at = rng.below(body.len());
            body[at] = rng.pick(&[b'\r', b'\n', b'-', b':', b'"', b';', 0, 0xff, b' ']);
        }
    }
    body
}

#[test]
fn busboy_parses_like_busboy() {
    let mut rng = Rng(0x2545_f491_4f6c_dd1d);
    let boundaries: &[(&str, &[u8])] = &[
        ("multipart/form-data; boundary=b", b"b"),
        ("multipart/form-data; boundary=XyZ", b"XyZ"),
        (
            "multipart/form-data;boundary=----WebKitFormBoundaryABC123",
            b"----WebKitFormBoundaryABC123",
        ),
        ("Multipart/Form-Data; BOUNDARY=\"q b\"", b"q b"),
        (
            "multipart/form-data; charset=utf-8; boundary=\"a\\\"b\"",
            b"a\"b",
        ),
        ("multipart/form-data; boundary=x; boundary=y", b"x"),
        ("multipart/form-data; boundary=\"\"", b""),
        (
            "multipart/form-data; boundary=\"\u{e9}\"",
            "\u{e9}".as_bytes(),
        ),
        ("multipart/form-data ; boundary=b", b"b"),
    ];
    let odd_types = [
        "multipart/form-data",
        "multipart/mixed; boundary=b",
        "text/plain",
        "multipart/form-data; boundary=",
        "multipart/",
        "/form-data",
        "multipart/form-data; boundary",
        "multipart/form-data; boundary=\"open",
        "",
        "multipart/form-data;",
        "multipart/form-data; boundary=b ",
    ];
    let charsets = [
        None,
        Some("latin1"),
        Some("utf8"),
        Some("utf16le"),
        Some("base64"),
        Some("bogus"),
    ];
    // Edge cases first: a file part after the closing delimiter that never ends (busboy
    // waits for it; the delimiter's callback swallows the next boundary, so it takes two),
    // a lone `-` or `\r` after a boundary, two boundaries in a row.
    let fixed: &[&[u8]] = &[
        b"--b\r\nContent-Disposition: form-data; name=\"a\"\r\n\r\nv\r\n--b--\r\n--b\r\n\r\n--b\r\nContent-Disposition: form-data; name=\"f\"; filename=\"x\"\r\n\r\ndata",
        b"--b\r\nContent-Disposition: form-data; name=\"a\"\r\n\r\nv\r\n--b--\r\n--b\r\nContent-Disposition: form-data; name=\"f\"; filename=\"x\"\r\n\r\ndata",
        b"--b\r\nContent-Disposition: form-data; name=\"a\"\r\n\r\nv\r\n--b--\r\n--b\r\nContent-Disposition: form-data; name=\"c\"\r\n\r\nw\r\n--b--",
        b"--b\r\nContent-Disposition: form-data; name=\"a\"\r\n\r\nv\r\n--b-\r\n--b--",
        b"--b\r\nContent-Disposition: form-data; name=\"a\"\r\n\r\nv\r\n--b\r\r\n--b--",
        b"--b\r\n--b\r\nContent-Disposition: form-data; name=\"a\"\r\n\r\nv\r\n--b--",
        b"--b\r\nContent-Disposition: form-data; name=\"a\"\r\n\r\nv\r\n--b--\r\n--b\r\nContent-Disposition: form-data; name=\"h\"",
    ];
    let mut cases = Vec::new();
    for body in fixed {
        cases.push(BusboyCase {
            content_type: JsString::from("multipart/form-data; boundary=b"),
            body: body.to_vec(),
            limits: Vec::new(),
            preserve_path: false,
            def_param_charset: Some("latin1"),
            def_charset: None,
        });
    }
    for i in 0..3600 {
        let (content_type, boundary) = if i % 37 == 0 {
            (rng.pick(&odd_types).to_owned(), b"b".as_slice())
        } else {
            let (t, b) = rng.pick(boundaries);
            (t.to_owned(), b)
        };
        let body = busboy_body(&mut rng, boundary);
        let mut limits = Vec::new();
        if rng.chance(25) {
            for (key, values) in [
                ("fieldSize", [1.0, 3.0, 5.0, 40.0]),
                ("fileSize", [1.0, 4.0, 6.0, 1e9]),
                ("files", [0.0, 1.0, 2.0, 5.0]),
                ("fields", [0.0, 1.0, 2.0, 5.0]),
                ("parts", [0.0, 1.0, 2.0, 3.0]),
            ] {
                if rng.chance(40) {
                    limits.push((key, rng.pick(&values)));
                }
            }
        }
        cases.push(BusboyCase {
            content_type: JsString::from_latin1(
                &content_type
                    .chars()
                    .map(|c| c as u32 as u8)
                    .collect::<Vec<u8>>(),
            ),
            body,
            limits,
            preserve_path: rng.chance(15),
            def_param_charset: if rng.chance(70) {
                Some("latin1")
            } else {
                rng.pick(&charsets)
            },
            def_charset: if rng.chance(70) {
                None
            } else {
                rng.pick(&charsets)
            },
        });
    }
    let input = json!({
        "cases": cases.iter().map(|c| json!({
            "ct": units(&c.content_type),
            "body": b64(&c.body),
            "limits": c.limits.iter().map(|(k, v)| (k.to_string(), json!(number::to_string(*v)))).collect::<serde_json::Map<_, _>>(),
            "preservePath": c.preserve_path,
            "defParamCharset": c.def_param_charset,
            "defCharset": c.def_charset,
        })).collect::<Vec<_>>(),
    });
    let expected = node(&format!("{COMMON}{BUSBOY}"), &input);
    // The tables, from busboy's source (multipart.js has its own TOKEN and FIELD_VCHAR,
    // equal to utils.js's).
    for (name, table) in busboy::tables() {
        let ours = serde_json::to_string(&table.to_vec()).unwrap();
        let theirs = expected["tables"][name].as_array().unwrap();
        assert!(!theirs.is_empty(), "{name} not found in busboy's source");
        for found in theirs {
            assert_eq!(found.as_str().unwrap(), ours, "busboy's {name}");
        }
    }
    let mut kinds = std::collections::BTreeMap::new();
    for (index, case) in cases.iter().enumerate() {
        let ours = ours_busboy(case);
        let theirs = &expected["out"][index];
        let kind = theirs["finish"].as_str().map_or_else(
            || "throws".to_owned(),
            |f| f.split(':').next().unwrap().to_owned(),
        );
        *kinds.entry(kind).or_insert(0) += 1;
        assert_eq!(
            ours,
            *theirs,
            "case {index}: Content-Type {:?}, limits {:?}, body {:?}",
            case.content_type.to_string_lossy(),
            case.limits,
            String::from_utf8_lossy(&case.body)
        );
    }
    // The cases reach every ending.
    for kind in ["closed", "error", "hang", "throws"] {
        assert!(
            kinds.get(kind).copied().unwrap_or(0) > 0,
            "no case ends with {kind}: {kinds:?}"
        );
    }
}

// ---------------------------------------------------------------------------------------
// multer and Nest

const MULTER: &str = r#"
const pe = process.env.NEST_ULTRAFAST_MULTER_ORACLE || (repo + '/node_modules/@nestjs/platform-express');
const multerPath = require.resolve('multer', { paths: [pe] });
const multer = require(multerPath);
const { Readable } = require('stream');
const lim = (v) => v === 'undefined' ? undefined : v === 'null' ? null : Number(v);
const opts = (o) => {
  if (o === null) return undefined;
  const r = {};
  for (const [k, v] of Object.entries(o)) {
    if (k === 'limits') { if (v === null) r.limits = null; else { r.limits = {}; for (const [lk, lv] of v) r.limits[lk] = lim(lv); } }
    else r[k] = v;
  }
  return r;
};
(async () => {
  const utils = await import(require('url').pathToFileURL(pe + '/multer/multer/multer.utils.js'));
  const out = [];
  for (const c of input.cases) {
    let m;
    try { m = multer(utils.applyDefaultLimits(utils.mergeMulterOptions(opts(c.module), opts(c.local)))); }
    catch (e) { out.push({ ctor: 1 }); continue; }
    const a = c.accept;
    const mw = a.kind === 'single' ? m.single(a.name) : a.kind === 'array' ? m.array(a.name, a.max === null ? undefined : a.max)
      : a.kind === 'fields' ? m.fields(a.fields.map(([name, max]) => (max === null ? { name } : { name, maxCount: max })))
      : a.kind === 'none' ? m.none() : m.any();
    const req = new Readable({ read() {} });
    req.headers = {};
    if (c.ct !== null) req.headers['content-type'] = str(c.ct);
    if (c.hasBody) req.headers['content-length'] = String(Buffer.from(c.body, 'base64').length);
    req.push(Buffer.from(c.body, 'base64'));
    req.push(null);
    let settled = null;
    const run = (async () => {
      await utils.runMulter(mw, req, {});
      // From 12.6.1.
      if (utils.rejectPrototypePoisoning) await utils.rejectPrototypePoisoning(m.storage, req);
    })().then(() => { settled = { ok: 1 }; }, (e) => { settled = { e }; });
    for (let i = 0; i < 40 && settled === null; i++) await ticks(1);
    if (settled === null) { out.push({ hang: 1 }); continue; }
    if (settled.e) {
      const e = settled.e;
      if (typeof e.getStatus === 'function') out.push({ status: e.getStatus(), response: enc(e.getResponse()) });
      else out.push({ error: e.message });
      continue;
    }
    if (req.body === undefined && !('file' in req) && !('files' in req)) { out.push({ skipped: 1 }); continue; }
    const r = { body: enc(req.body) };
    if ('file' in req) r.file = enc(req.file);
    if ('files' in req) r.files = enc(req.files);
    out.push(r);
  }
  process.stdout.write(JSON.stringify(out));
})();
"#;

/// Values as the Node side encodes them.
fn encode(v: &Value) -> Json {
    if let Some(bytes) = nest_ultrafast_runtime::js::node::bytes_of(v) {
        return json!({ "b": b64(&bytes) });
    }
    match v {
        Value::Undefined => json!({ "u": 1 }),
        Value::Null => Json::Null,
        Value::Bool(b) => json!(b),
        Value::Number(n) => json!({ "n": number::to_string(*n) }),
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

/// `limits` absent, `null`, or its entries.
type LimitSet = Option<Option<Vec<(&'static str, Limit)>>>;

#[derive(Clone)]
struct Opts {
    limits: LimitSet,
    preserve_path: Option<bool>,
    def_param_charset: Option<&'static str>,
}

impl Opts {
    fn given(&self) -> Given {
        Given {
            limits: self.limits.as_ref().map(|l| {
                l.as_ref()
                    .map(|l| l.iter().map(|(k, v)| (JsString::from(*k), *v)).collect())
            }),
            preserve_path: self.preserve_path.map(Value::Bool),
            def_param_charset: self.def_param_charset.map(Value::str),
            def_charset: None,
        }
    }

    fn json(&self) -> Json {
        let mut object = serde_json::Map::new();
        if let Some(limits) = &self.limits {
            object.insert(
                "limits".into(),
                match limits {
                    None => Json::Null,
                    Some(limits) => json!(
                        limits
                            .iter()
                            .map(|(k, v)| json!([
                                k,
                                match v {
                                    Limit::Undefined => "undefined".to_owned(),
                                    Limit::Null => "null".to_owned(),
                                    Limit::Number(n) => number::to_string(*n),
                                }
                            ]))
                            .collect::<Vec<_>>()
                    ),
                },
            );
        }
        if let Some(p) = self.preserve_path {
            object.insert("preservePath".into(), json!(p));
        }
        if let Some(c) = self.def_param_charset {
            object.insert("defParamCharset".into(), json!(c));
        }
        Json::Object(object)
    }
}

fn accept_json(accept: &Accept) -> Json {
    let max = |m: &Option<f64>| m.map_or(Json::Null, |m| json!(m));
    match accept {
        Accept::Single(name) => json!({ "kind": "single", "name": name.to_string_lossy() }),
        Accept::Array(name, m) => {
            json!({ "kind": "array", "name": name.to_string_lossy(), "max": max(m) })
        }
        Accept::Fields(fields) => {
            json!({ "kind": "fields", "fields": fields.iter().map(|(n, m)| json!([n.to_string_lossy(), max(m)])).collect::<Vec<_>>() })
        }
        Accept::None => json!({ "kind": "none" }),
        Accept::Any => json!({ "kind": "any" }),
    }
}

fn ours_multer(
    content_type: Option<&JsString>,
    has_body: bool,
    body: &[u8],
    module: &Opts,
    local: &Opts,
    accept: &Accept,
    release: Release,
) -> Json {
    let options = match multer::merge(&module.given(), &local.given(), release) {
        Ok(options) => options,
        Err(_) => return json!({ "ctor": 1 }),
    };
    match multer::run(content_type, has_body, body, &options, accept, release) {
        multer::Outcome::Skipped => json!({ "skipped": 1 }),
        multer::Outcome::Parsed { body, file, files } => {
            let mut out = serde_json::Map::new();
            out.insert("body".into(), encode(&body));
            if let Some(file) = file {
                out.insert("file".into(), encode(&file));
            }
            if let Some(files) = files {
                out.insert("files".into(), encode(&files));
            }
            Json::Object(out)
        }
        multer::Outcome::Failed(thrown) => match &thrown {
            Thrown::Http { status, body, .. } => {
                json!({ "status": status, "response": encode(body) })
            }
            Thrown::Unsupported(why) if why.contains("never gets a response") => {
                json!({ "hang": 1 })
            }
            Thrown::Error(error) => json!({ "error": error.text().trim_start_matches("Error: ") }),
            other => json!({ "refused": format!("{other:?}") }),
        },
    }
}

fn multer_part(rng: &mut Rng, boundary: &str) -> Vec<u8> {
    let names = [
        "a",
        "a",
        "b",
        "a[]",
        "a[b]",
        "a[0]",
        "a[1]",
        "a[2][x]",
        "a[x][y]",
        "tags[3]",
        "t[1001]",
        "t[5]x",
        "__proto__",
        "__proto__[x]",
        "constructor[prototype][x]",
        "constructor[x]",
        "x[y][z][w][v][u]",
        "x[y][z][w][v][u][t]",
        "",
        "na%22me",
        "na%0aMe",
        "[x]",
        "a[",
        "a[][b]",
        "file",
        "files",
        "doc",
        "\u{e9}",
        "toString",
        "a[0][0]",
        "a[length]",
    ];
    let files = [
        "file", "file", "files", "files", "doc", "avatar", "a", "other", "x[y]",
    ];
    let filenames = [
        "f.txt",
        "dir/f.txt",
        "C:\\\\x\\\\y.png",
        "",
        "a%22b%0D",
        "..",
        "\u{e9}.txt",
    ];
    let values: &[&[u8]] = &[
        b"",
        b"v",
        b"hello world",
        b"\xc3\xa9",
        b"\xff",
        b"12345678901234567890",
    ];
    let mut out = format!("--{boundary}\r\n").into_bytes();
    if rng.chance(55) {
        let name = rng.pick(&names);
        out.extend(format!("Content-Disposition: form-data; name=\"{name}\"\r\n").bytes());
        if rng.chance(10) {
            out.extend(rng.pick(&[
                b"Content-Type: text/plain; charset=utf16le\r\n" as &[u8],
                b"Content-Type: text/plain; charset=koi8-r\r\n",
                b"Content-Type: text/plain; charset=latin1\r\n",
            ]));
        }
        out.extend(b"\r\n");
        out.extend_from_slice(rng.pick(values));
    } else if rng.chance(94) {
        let name = rng.pick(&files);
        let filename = rng.pick(&filenames);
        if rng.chance(8) {
            out.extend(format!("Content-Disposition: form-data; name=\"{name}\"; filename*=utf-8''nul%00.txt\r\n").bytes());
        } else if rng.chance(6) {
            out.extend(b"Content-Disposition: form-data; filename=\"anon.txt\"\r\n");
        } else {
            out.extend(
                format!(
                    "Content-Disposition: form-data; name=\"{name}\"; filename=\"{filename}\"\r\n"
                )
                .bytes(),
            );
        }
        out.extend(rng.pick(&[
            b"Content-Type: text/plain\r\n" as &[u8],
            b"Content-Type: image/png\r\n",
            b"",
            b"Content-Transfer-Encoding: binary\r\n",
        ]));
        out.extend(b"\r\n");
        out.extend_from_slice(rng.pick(values));
    } else {
        out.extend(b"Content-Disposition: form-data\r\n\r\nnameless");
    }
    out.extend(b"\r\n");
    out
}

#[test]
fn multer_and_nest_handle_uploads_like_nest() {
    let release = match std::env::var("NEST_ULTRAFAST_MULTER_RELEASE").as_deref() {
        Ok("12.5.0" | "12.5.1" | "12.6.0") => Release {
            from_12_6_1: false,
            from_12_7_0: false,
        },
        Ok(r) if r.starts_with("12.7.") => Release::CURRENT,
        // The installed 12.6.3.
        _ => Release {
            from_12_6_1: true,
            from_12_7_0: false,
        },
    };
    let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
    let limit_sets: Vec<LimitSet> = vec![
        None,
        Some(None),
        Some(Some(vec![])),
        Some(Some(vec![("fileSize", Limit::Number(5.0))])),
        Some(Some(vec![
            ("fileSize", Limit::Number(0.0)),
            ("files", Limit::Number(1.0)),
        ])),
        Some(Some(vec![("files", Limit::Number(1.0))])),
        Some(Some(vec![("fields", Limit::Number(2.0))])),
        Some(Some(vec![("parts", Limit::Number(3.0))])),
        Some(Some(vec![("parts", Limit::Number(f64::NAN))])),
        Some(Some(vec![("fieldSize", Limit::Number(4.0))])),
        Some(Some(vec![("fieldSize", Limit::Number(f64::INFINITY))])),
        Some(Some(vec![("fieldNameSize", Limit::Number(3.0))])),
        Some(Some(vec![("fieldNameSize", Limit::Null)])),
        Some(Some(vec![("fieldNestingDepth", Limit::Number(2.0))])),
        Some(Some(vec![("fieldNestingDepth", Limit::Null)])),
        Some(Some(vec![("fieldArrayIndexLimit", Limit::Number(3.0))])),
        Some(Some(vec![(
            "fieldArrayIndexLimit",
            Limit::Number(f64::INFINITY),
        )])),
        Some(Some(vec![
            ("fileSize", Limit::Undefined),
            ("files", Limit::Null),
        ])),
        Some(Some(vec![("fileSize", Limit::Number(-1.0))])),
        Some(Some(vec![("files", Limit::Number(1.5))])),
    ];
    let accepts = vec![
        Accept::Single(JsString::from("file")),
        Accept::Array(JsString::from("files"), Some(2.0)),
        Accept::Array(JsString::from("files"), None),
        Accept::Fields(vec![
            (JsString::from("file"), Some(1.0)),
            (JsString::from("doc"), None),
            (JsString::from("file"), Some(2.0)),
        ]),
        Accept::Fields(vec![
            (JsString::from("avatar"), Some(0.0)),
            (JsString::from("x[y]"), Some(1.0)),
        ]),
        Accept::None,
        Accept::Any,
    ];
    let content_types = [
        "multipart/form-data; boundary=B",
        "multipart/form-data; boundary=B",
        "multipart/form-data; boundary=B",
        "Multipart/Form-Data; boundary=\"B\"",
        "multipart/mixed; boundary=B",
        "multipart/form-data",
        "multipart/form-data; boundary=B; x",
        "multipart/form-data; boundary=\"B\\\"\"",
        "application/json",
        "multipart/x+y+z; boundary=B",
        "multipart/form-data;boundary=B;charset=\"x\"",
        "multipart/form-data; boundary = B",
    ];
    struct Case {
        content_type: Option<JsString>,
        has_body: bool,
        body: Vec<u8>,
        module: Opts,
        local: Opts,
        accept: Accept,
    }
    let mut cases = Vec::new();
    for _ in 0..2400 {
        let mut body = Vec::new();
        for _ in 0..rng.below(6) {
            body.extend(multer_part(&mut rng, "B"));
        }
        body.extend(b"--B--\r\n");
        if rng.chance(2) {
            // A file part after the closing delimiter and a junk boundary: busboy never ends.
            body.extend(b"--B\r\n\r\n");
            body.extend(multer_part(&mut rng, "B"));
            body.truncate(body.len() - 2);
        }
        if rng.chance(6) {
            let at = rng.below(body.len());
            body.truncate(at);
        }
        let opts = |rng: &mut Rng| Opts {
            limits: if rng.chance(50) {
                None
            } else {
                rng.pick(&limit_sets)
            },
            preserve_path: rng.chance(10).then_some(true),
            def_param_charset: rng.chance(10).then(|| rng.pick(&["utf8", "latin1", ""])),
        };
        let module = if rng.chance(40) {
            opts(&mut rng)
        } else {
            Opts {
                limits: None,
                preserve_path: None,
                def_param_charset: None,
            }
        };
        let local = opts(&mut rng);
        cases.push(Case {
            content_type: if rng.chance(3) {
                None
            } else {
                Some(JsString::from(rng.pick(&content_types)))
            },
            has_body: !rng.chance(3),
            body,
            module,
            local,
            accept: rng.pick(&accepts),
        });
    }
    let input = json!({
        "cases": cases.iter().map(|c| json!({
            "ct": c.content_type.as_ref().map_or(Json::Null, units),
            "hasBody": c.has_body,
            "body": b64(&c.body),
            "module": c.module.json(),
            "local": c.local.json(),
            "accept": accept_json(&c.accept),
        })).collect::<Vec<_>>(),
    });
    let expected = node(&format!("{COMMON}{MULTER}"), &input);
    let mut kinds = std::collections::BTreeMap::new();
    for (index, case) in cases.iter().enumerate() {
        let ours = ours_multer(
            case.content_type.as_ref(),
            case.has_body,
            &case.body,
            &case.module,
            &case.local,
            &case.accept,
            release,
        );
        let theirs = &expected[index];
        let kind = theirs
            .as_object()
            .and_then(|o| o.keys().next().cloned())
            .unwrap_or_default();
        let kind = match theirs.get("status") {
            Some(status) => format!("status {status}"),
            None => kind,
        };
        *kinds.entry(kind).or_insert(0) += 1;
        assert_eq!(
            ours,
            *theirs,
            "case {index}: {:?} accept {:?} module {} local {} body {:?}",
            case.content_type.as_ref().map(JsString::to_string_lossy),
            case.accept,
            case.module.json(),
            case.local.json(),
            String::from_utf8_lossy(&case.body)
        );
    }
    eprintln!("multer outcomes: {kinds:?}");
    for kind in [
        "body",
        "skipped",
        "ctor",
        "hang",
        "status 400",
        "status 413",
        "status 415",
        "error",
    ] {
        assert!(
            kinds.get(kind).copied().unwrap_or(0) > 0,
            "no case gives {kind}: {kinds:?}"
        );
    }
}
