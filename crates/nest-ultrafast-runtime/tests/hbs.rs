//! The Handlebars subset (`packages::hbs`) checked against the installed hbs in a Node.js
//! process: generated templates of every supported form (nested blocks, `else` chains,
//! `~`, comments, escaped mustaches, odd whitespace) and strings of random template
//! tokens, each rendered with generated contexts (every kind of value: `NaN`, `-0`,
//! nested arrays, objects without a prototype, lone surrogates), as hbs renders them
//! (its Handlebars instance and its runtime options).
//!
//! A generated template must be accepted; a string of random tokens may be refused, and
//! must render as in Node when it is not. The build's check of the same templates
//! (frontend/lib/packages/hbs.mjs `templateProblem`) must refuse exactly what the port
//! refuses. The same goes for Handlebars without hbs, as @fastify/view calls it
//! (`Template::render_direct`). Needs `node` on PATH and the repository's
//! `node_modules` (hbs, a dependency of `difftest/apps/sample-15-mvc`).

mod schema_oracle;

use std::{
    io::Write,
    process::{Command, Stdio},
};

use nest_ultrafast_runtime::{
    Thrown,
    js::{JsString, Object, Value},
    packages::hbs::{ARRAY_NAMES, NUMBER_NAMES, STRING_NAMES, Template, express},
    releases::{self, Releases},
};
use schema_oracle::{Rng, encode};
use serde_json::{Value as Json, json};

const SCRIPT: &str = r#"
import { createRequire } from 'node:module';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
const { templateProblem } = await import(pathToFileURL(resolve(process.cwd(), '../../frontend/lib/packages/hbs.mjs')));
const [direct, input] = JSON.parse(readFileSync(0, 'utf8'));
const app = (name) => createRequire(resolve(process.cwd(), `../../difftest/apps/${name}/package.json`));
const handlebars = direct ? app('fastify-views')('handlebars') : app('sample-15-mvc')('hbs').handlebars;
if (direct) handlebars.log = () => {};
const str = (u) => String.fromCharCode(...u);
const units = (s) => Array.from({ length: s.length }, (_, i) => s.charCodeAt(i));
const dec = (v) => v === null ? null : typeof v === 'boolean' ? v : 'u' in v ? undefined
  : 'n' in v ? Number(v.n) : 's' in v ? str(v.s) : 'a' in v ? v.a.map(dec)
  : Object.assign(v.null ? Object.create(null) : {}, Object.fromEntries(v.o.map(([k, x]) => [str(k), dec(x)])));
const options = direct ? undefined : { allowProtoMethodsByDefault: true, allowProtoPropertiesByDefault: true };
const own = new Set(Object.getOwnPropertyNames(Object.prototype));
const names = (p) => Object.getOwnPropertyNames(p).filter((n) => !own.has(n) && n !== 'length');
process.stdout.write(JSON.stringify({
  handlebars: handlebars.VERSION,
  names: [String, Array, Number].map((c) => names(c.prototype)),
  problems: input.map(({ template }) => templateProblem(handlebars, template)),
  cases: input.map(({ template, contexts }) => {
    let compiled;
    try { compiled = handlebars.compile(template, {}); } catch (e) { return contexts.map(() => ({ error: String(e).toWellFormed() })); }
    return contexts.map((c) => {
      try { return { text: units(compiled(dec(c), options)) }; } catch (e) { return { error: String(e).toWellFormed() }; }
    });
  }),
}));
"#;

fn node(input: &Json) -> Json {
    let mut child = Command::new("node")
        .args(["--input-type=module", "-e", SCRIPT])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .expect("run node");
    let mut stdin = child.stdin.take().unwrap();
    stdin.write_all(input.to_string().as_bytes()).unwrap();
    drop(stdin);
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success(), "node failed");
    serde_json::from_slice(&output.stdout).expect("node prints JSON")
}

const TEXT: &[&str] = &[
    "",
    " ",
    "\n",
    "\r\n",
    "  \n",
    "\n  ",
    "\n\n",
    "\t",
    "x",
    "<p>",
    "</p>\n",
    "a & b ",
    "  word  ",
    "\u{1F600}",
    "\u{a0}\n",
    "'\"`=",
];

/// Text that changes how what follows it is read, so it often makes the rest of a
/// template invalid.
const ODD_TEXT: &[&str] = &["}", "}}", "{", "\\", "\\\\", "\\{{a}} b"];

const PATHS: &[&str] = &[
    "a",
    "b",
    "c",
    "list",
    "obj",
    "obj.a",
    "obj/b",
    "obj.list.length",
    "list.length",
    "list.[0]",
    "list.0.a",
    "list.1.a",
    "this",
    ".",
    "this.a",
    "this/b",
    "./a",
    "[a]",
    "[odd name]",
    "obj.[odd name]",
    "../a",
    "../../b",
    "../this",
    "..",
    "../obj.a",
    "missing",
    "missing.deep.er",
    "@index",
    "@key",
    "@first",
    "@last",
    "a-b",
    "\u{e9}",
    "thisx",
    "elsewhere",
];

fn space(rng: &mut Rng) -> &'static str {
    rng.pick(&["", "", "", " ", "\n", "  "])
}

/// A template of the supported forms.
fn template(rng: &mut Rng, depth: u32) -> String {
    let mut out = String::new();
    for _ in 0..1 + rng.below(6) {
        let tilde = |rng: &mut Rng| if rng.below(5) == 0 { "~" } else { "" };
        let (open, close) = (tilde(rng), tilde(rng));
        let (before, after) = (space(rng), space(rng));
        let path = rng.pick(PATHS);
        match rng.below(if depth == 0 { 9 } else { 13 }) {
            0..=3 => out.push_str(rng.pick(TEXT)),
            4 | 5 => out.push_str(&format!("{{{{{open}{before}{path}{after}{close}}}}}")),
            6 => out.push_str(&format!("{{{{{open}{{{before}{path}{after}}}{close}}}}}")),
            7 => out.push_str(&format!("{{{{{open}&{before}{path}{after}{close}}}}}")),
            8 => {
                let text = rng.pick(&["", " note ", " }} ", "{{a}}", "\n", "-", "--"]);
                // `}}` ends a comment without dashes.
                if rng.below(2) == 0 && !text.contains("}}") {
                    out.push_str(&format!("{{{{{open}!{text}{close}}}}}"));
                } else {
                    out.push_str(&format!("{{{{{open}!--{text}--{close}}}}}"));
                }
            }
            _ => out.push_str(&block(rng, depth, &format!("{open}#"), close)),
        }
        if rng.below(60) == 0 {
            out.push_str(rng.pick(ODD_TEXT));
        }
    }
    out
}

fn block(rng: &mut Rng, depth: u32, open: &str, close: &str) -> String {
    let helper = rng.pick(&["if", "unless", "each"]);
    let mut out = format!(
        "{{{{{open}{helper} {}{}{close}}}}}{}",
        rng.pick(PATHS),
        space(rng),
        template(rng, depth - 1)
    );
    for _ in 0..rng.below(3) {
        out.push_str(&format!(
            "{{{{{}else {} {}{}}}}}{}",
            rng.pick(&["", "", "~"]),
            rng.pick(&["if", "unless", "each"]),
            rng.pick(PATHS),
            rng.pick(&["", "", "~", " "]),
            template(rng, depth - 1)
        ));
    }
    if rng.below(2) == 0 {
        out.push_str(rng.pick(&["{{else}}", "{{^}}", "{{~else~}}", "{{ else }}", "{{~^}}"]));
        out.push_str(&template(rng, depth - 1));
    }
    let (open, close) = (rng.pick(&["", "", "~"]), rng.pick(&["", "", "~"]));
    out.push_str(&format!("{{{{{open}/{helper}{close}}}}}"));
    out
}

const TOKENS: &[&str] = &[
    // Whole forms outside the subset, which only luck would build from the rest.
    "{{#with a}}x{{/with}}",
    "{{#a}}x{{/a}}",
    "{{^a}}x{{/a}}",
    "{{lookup a b}}",
    "{{#each list as |v|}}x{{/each}}",
    "{{@root.a}}",
    "{{#if a b}}x{{/if}}",
    "{{#if (a)}}x{{/if}}",
    "{{",
    "}}",
    "{{{",
    "}}}",
    "{{&",
    "{{#if ",
    "{{/if}}",
    "{{#each ",
    "{{/each}}",
    "{{else}}",
    "{{^}}",
    "{{else if ",
    "{{!",
    "{{!--",
    "--}}",
    "~",
    "a",
    "b",
    ".",
    "/",
    "..",
    "../",
    "this",
    "[",
    "]",
    "\\",
    " ",
    "\n",
    "x",
    "list",
    "@index",
    "@",
    "1",
    "-1.5",
    "true",
    "null",
    "as |v|",
    "\"s\"",
    "(",
    ")",
    "=",
    "{{>p}}",
    "{{{{",
    "}}}}",
    "{{a}}",
    "{{{b}}}",
    "else",
    "if",
    "lookup",
    "toString",
    "{{~",
    "~}}",
    "{{/",
    "{{#",
];

fn soup(rng: &mut Rng) -> String {
    (0..1 + rng.below(10)).map(|_| rng.pick(TOKENS)).collect()
}

fn context(rng: &mut Rng) -> Value {
    let keys = [
        "a",
        "b",
        "c",
        "list",
        "obj",
        "odd name",
        "a-b",
        "\u{e9}",
        "thisx",
        "elsewhere",
    ];
    let mut entries = Vec::new();
    for key in keys {
        if rng.below(5) == 0 {
            continue;
        }
        let value = match key {
            "list" if rng.below(4) != 0 => {
                Value::array((0..rng.below(4)).map(|_| item(rng)).collect())
            }
            "obj" if rng.below(4) != 0 => item(rng),
            "a" | "b" if rng.below(2) == 0 => {
                Value::str(rng.pick(&["<b>&\"'`=</b>", "plain", "1", "\n"]))
            }
            _ => rng.value(2),
        };
        entries.push((JsString::from(key), value));
    }
    rng.shuffle(&mut entries);
    rng.object(entries)
}

fn item(rng: &mut Rng) -> Value {
    if rng.below(3) == 0 {
        return rng.value(1);
    }
    let mut entries = Vec::new();
    for key in ["a", "b", "list", "odd name", "7", "0"] {
        if rng.below(2) == 0 {
            entries.push((JsString::from(key), rng.value(1)));
        }
    }
    // What JSON can have where a view looks for functions.
    if rng.below(8) == 0 {
        let name = rng.pick(&["toHTML", "toString", "valueOf"]);
        entries.push((JsString::from(name), rng.value(0)));
    }
    if rng.below(12) == 0 {
        let mut bare = Object::with_null_prototype();
        for (key, value) in entries {
            bare.set(key, value);
        }
        return Value::from_object(bare);
    }
    rng.object(entries)
}

#[test]
fn templates_render_like_the_package() {
    compare(false);
}

#[test]
fn templates_render_like_handlebars_alone() {
    compare(true);
}

fn compare(direct: bool) {
    let mut rng = Rng::new(0x15_0e5c);
    let mut cases: Vec<(String, bool, Vec<Value>)> = Vec::new();
    for _ in 0..7_000 {
        let source = template(&mut rng, 2);
        cases.push((source, true, (0..6).map(|_| context(&mut rng)).collect()));
    }
    for _ in 0..30_000 {
        cases.push((soup(&mut rng), false, vec![context(&mut rng)]));
    }
    let input: Vec<Json> = cases
        .iter()
        .map(|(source, _, contexts)| {
            json!({
                "template": source,
                "contexts": contexts.iter().map(encode).collect::<Vec<_>>(),
            })
        })
        .collect();
    let answer = node(&json!([direct, input]));

    // Node releases add names; the oracle's must all be known.
    for (names, ours) in
        answer["names"]
            .as_array()
            .unwrap()
            .iter()
            .zip([STRING_NAMES, ARRAY_NAMES, NUMBER_NAMES])
    {
        for name in names.as_array().unwrap() {
            let name = name.as_str().unwrap();
            assert!(ours.contains(&name), "`{name}` of a built-in prototype");
        }
    }

    let version: Vec<u32> = answer["handlebars"]
        .as_str()
        .unwrap()
        .split('.')
        .map(|part| part.parse().expect("a release of handlebars"))
        .collect();
    let switches = Releases {
        to_html_checked: version[..] >= [4, 7, 10][..],
        ..Releases::LATEST
    };
    let _realm = nest_ultrafast_runtime::realm::enter();
    let (mut rendered, mut threw, mut refused, mut soups) = (0, 0, 0, 0);
    let mut failures = Vec::new();
    for (((source, supported, contexts), expected), problem) in cases
        .iter()
        .zip(answer["cases"].as_array().unwrap())
        .zip(answer["problems"].as_array().unwrap())
    {
        let parsed = Template::parse(source);
        if parsed.is_ok() != problem.is_null() {
            failures.push(format!(
                "{source:?}\n  build: {problem}\n  port: {parsed:?}"
            ));
        }
        let parsed = match parsed {
            Ok(parsed) => parsed,
            Err(why) => {
                // `ODD_TEXT` can make a generated template invalid in Node too, or a call
                // of a helper `else` (`{` before `{{else if x}}`).
                let invalid = expected[0].get("text").is_none() || source.contains("{{{else");
                if *supported && !invalid {
                    failures.push(format!("{source:?}\n  refused: {why:?}"));
                }
                continue;
            }
        };
        soups += usize::from(!supported);
        for (context, expected) in contexts.iter().zip(expected.as_array().unwrap()) {
            let got = releases::with(switches, || {
                if direct {
                    parsed.render_direct(context)
                } else {
                    parsed.render(context)
                }
            });
            let same = match (&got, expected.get("text")) {
                (Err(Thrown::Unsupported(_)), _) => {
                    refused += 1;
                    true
                }
                (Ok(text), Some(expected)) => {
                    rendered += 1;
                    json!(text.units()) == *expected
                }
                (Err(_), None) => {
                    threw += 1;
                    true
                }
                _ => false,
            };
            if !same {
                failures.push(format!(
                    "{source:?}\n  context: {}\n  node: {}\n  port: {got:?}",
                    encode(context),
                    readable(expected),
                ));
            }
        }
    }
    println!(
        "{rendered} rendered, {threw} threw, {refused} refused, {soups} token strings accepted"
    );
    assert!(
        failures.is_empty(),
        "{} differ:\n{}",
        failures.len(),
        failures[..failures.len().min(12)].join("\n")
    );
    assert!(rendered >= 35_000, "{rendered} rendered");
    assert!(soups >= 3_000, "{soups} token strings accepted");
    assert!(threw >= 100, "{threw} threw");
    assert!(refused * 20 < rendered, "{refused} refused");
}

/// The errors of the oldest supported hbs (4.1.1) and handlebars (4.7.6), whose texts are
/// theirs or V8's: a `toHTML` that is no function, a `settings` without `views`.
#[test]
fn older_releases_fail_as_they_did() {
    let old = Releases {
        to_html_checked: false,
        view_settings_checked: false,
        ..Releases::LATEST
    };
    let _realm = nest_ultrafast_runtime::realm::enter();
    let template = Template::parse("{{a}}|{{{a}}}").unwrap();
    let html = Value::object(vec![(
        "a",
        Value::object(vec![("toHTML", Value::str("x"))]),
    )]);
    assert_eq!(
        template.render(&html).unwrap().to_string_lossy(),
        "[object Object]|[object Object]"
    );
    let text = |result: Result<JsString, Thrown>| match result.unwrap_err() {
        Thrown::Error(error) => error.text().to_owned(),
        other => panic!("{other:?}"),
    };
    assert_eq!(
        text(releases::with(old, || template.render(&html))),
        "TypeError: string.toHTML is not a function"
    );
    let settings = |value: Value| {
        let mut data = Object::new();
        data.set(JsString::from("settings"), value);
        text(releases::with(old, || {
            express("/views/page.hbs", data, false, &["/views".to_owned()])
        }))
    };
    assert_eq!(
        settings(Value::str("mine")),
        "TypeError [ERR_INVALID_ARG_TYPE]: The \"path\" argument must be of type string. Received undefined"
    );
    assert_eq!(
        settings(Value::Null),
        "TypeError: Cannot read properties of null (reading 'views')"
    );
}

fn readable(expected: &Json) -> String {
    match expected.get("text") {
        Some(units) => {
            let units: Vec<u16> = units
                .as_array()
                .unwrap()
                .iter()
                .map(|u| u.as_u64().unwrap() as u16)
                .collect();
            format!("{:?}", String::from_utf16_lossy(&units))
        }
        None => expected.to_string(),
    }
}
