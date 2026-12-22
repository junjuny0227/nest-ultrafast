//! Node's timer globals (M17b, frontend/lib/handler.mjs `timerCall`, runtime
//! `js/timers.rs`): the forms nest-ultrafast does not reproduce are located diagnostics
//! (the negative controls of difftest/apps/timers).
//!
//! These need Node.js and `npm install` at the repository root (for TypeScript and the
//! `@nestjs/*` and `@types/node` declarations).

use std::{
    path::{Path, PathBuf},
    process::Command,
};

const TSCONFIG: &str = include_str!("fixtures/unsupported-create-options/tsconfig.json");
const MAIN: &str = "import { NestFactory } from '@nestjs/core';\nimport { AppModule } from './app.module';\n\nasync function bootstrap() {\n  const app = await NestFactory.create(AppModule);\n  await app.listen(3000);\n}\nvoid bootstrap();\n";

/// `nest-ultrafast check` of an app whose `app.module.ts` is `module` (with `lib` in the
/// tsconfig's `compilerOptions` when given): success and stderr.
fn check(name: &str, module: &str, lib: Option<&str>) -> (bool, String) {
    check_with(name, module, lib, |_| {})
}

/// [`check`], with `prepare` run on the app's directory before the check.
fn check_with(
    name: &str,
    module: &str,
    lib: Option<&str>,
    prepare: impl Fn(&Path),
) -> (bool, String) {
    let app = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&app);
    let tsconfig = match lib {
        Some(lib) => TSCONFIG.replacen(
            "\"compilerOptions\": {",
            &format!("\"compilerOptions\": {{\n    \"lib\": {lib},"),
            1,
        ),
        None => TSCONFIG.to_owned(),
    };
    for (path, text) in [
        ("tsconfig.json", tsconfig),
        ("src/main.ts", MAIN.to_owned()),
        ("src/app.module.ts", module.to_owned()),
    ] {
        let path = app.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    prepare(&app);
    let output = Command::new(env!("CARGO_BIN_EXE_nest-ultrafast"))
        .args(["check", "--app", app.to_str().unwrap()])
        .output()
        .expect("run nest-ultrafast");
    (
        output.status.success(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

/// A module with one controller whose routes are `routes` (one method each, `r0`, `r1`,
/// ...): each route on its own lines, so that a diagnostic's line says which route it is.
fn module(routes: &[&str]) -> String {
    let mut text = String::from(
        "import { Controller, Get, Module } from '@nestjs/common';\n\n@Controller()\nexport class TimersController {\n  private tick() {}",
    );
    for (i, body) in routes.iter().enumerate() {
        text.push_str(&format!(
            "\n  @Get('r{i}')\n  r{i}() {{\n    {body}\n  }}\n"
        ));
    }
    text.push_str("}\n\n@Module({ controllers: [TimersController] })\nexport class AppModule {}\n");
    text
}

/// The line of route `index`'s body in [`module`]'s text.
fn line_of(index: usize) -> usize {
    8 + 5 * index
}

/// Each `(route, message, column)`: a diagnostic containing `message` at route `route`'s
/// body line, column `column`.
fn refused(name: &str, routes: &[&str], lib: Option<&str>, expected: &[(usize, &str, usize)]) {
    refused_with(name, routes, lib, |_| {}, expected);
}

/// [`refused`], with `prepare` run on the app's directory before the check.
fn refused_with(
    name: &str,
    routes: &[&str],
    lib: Option<&str>,
    prepare: impl Fn(&Path),
    expected: &[(usize, &str, usize)],
) {
    let (ok, stderr) = check_with(name, &module(routes), lib, prepare);
    assert!(!ok, "{name} was accepted:\n{stderr}");
    for (route, message, column) in expected {
        let at = format!("src/app.module.ts:{}:{column}", line_of(*route));
        let found = stderr.lines().enumerate().any(|(i, line)| {
            line.contains(message)
                && stderr
                    .lines()
                    .nth(i + 1)
                    .is_some_and(|next| next.trim_end().ends_with(&at))
        });
        assert!(found, "{name}: no `{message}` at {at}:\n{stderr}");
    }
}

/// Routes with the timer forms nest-ultrafast reproduces.
const SUPPORTED: [&str; 4] = [
    "const t = setTimeout(() => {}, 10); t.unref(); t.ref(); t.refresh(); clearTimeout(t); return t.hasRef();",
    "const t = setTimeout(() => {}, 1.5); const flags = { ref: t.hasRef() }; console.log(flags, [flags]); return JSON.stringify({ flags });",
    "const i = setInterval(async () => { await Promise.resolve(1); }, 10); i.close(); clearInterval(i); return 1;",
    "for (const n of [1, 2]) { setTimeout((x) => { console.log(n, typeof x); }); } return setTimeout(() => {}).unref().hasRef();",
];

#[test]
fn the_supported_forms_check() {
    let (ok, stderr) = check("timers-supported", &module(&SUPPORTED), None);
    assert!(ok, "{stderr}");
}

#[test]
fn callbacks_that_would_read_other_values_than_node_are_refused() {
    refused(
        "timers-captures",
        &[
            "const t = setTimeout(() => { clearTimeout(t); }, 10); return 1;",
            "setTimeout(() => { console.log(later); }, 5); const later = 1; return later;",
            "let n = 0; setTimeout(() => { console.log(n); }, 5); n = 1; return n;",
            "for (let i = 0; i < 3; i++) { setTimeout(() => { console.log(i); }, 5); } return 1;",
            "let n = 0; setTimeout(() => { n = 1; }, 5); return n;",
        ],
        None,
        &[
            (
                0,
                "`t` is read by a function made while its own declaration is computed: the function copies the variables it reads when it is made",
                47,
            ),
            (
                1,
                "`later` is declared after the function that reads it is made",
                36,
            ),
            (
                2,
                "`n` is assigned in this method: a function stored for later may only use variables that are never reassigned",
                47,
            ),
            (
                3,
                "`i` is assigned in this method: a function stored for later may only use variables that are never reassigned",
                66,
            ),
            (
                4,
                "`n` is a variable of the enclosing function: the callback of `setTimeout()` cannot assign it yet",
                35,
            ),
        ],
    );
}

#[test]
fn other_callbacks_arguments_and_timer_functions_are_refused() {
    refused(
        "timers-forms",
        &[
            "setTimeout(() => {}, 10, 'x'); return 1;",
            "setInterval(this.tick, 10); return 1;",
            "setImmediate(() => {}); return 1;",
        ],
        None,
        &[
            (
                0,
                "arguments of `setTimeout()` after the delay (passed on to the callback) are not supported yet",
                30,
            ),
            (
                1,
                "the callback of `setInterval()` must be an arrow function written here",
                17,
            ),
            (2, "`setImmediate()` is not supported yet", 5),
        ],
    );
}

#[test]
fn a_timeout_read_as_a_number_a_string_json_or_printed_is_refused() {
    refused(
        "timers-values",
        &[
            "const t = setTimeout(() => {}, 10); return +t;",
            "const t = setTimeout(() => {}, 10); return `${t}`;",
            "const t = setTimeout(() => {}, 10); return JSON.stringify(t);",
            "const t = setTimeout(() => {}, 10); console.log(t); return 1;",
            "const t = setTimeout(() => {}, 10); return String(t);",
        ],
        None,
        &[
            (
                0,
                "a `Timeout` used as a number or a string is not supported",
                49,
            ),
            (
                1,
                "a `Timeout` used as a number or a string is not supported",
                51,
            ),
            (2, "`JSON.stringify()` of a `Timeout` is not supported", 63),
            (3, "printing a `Timeout` is not supported", 53),
            (
                4,
                "a `Timeout` used as a number or a string is not supported",
                55,
            ),
        ],
    );
}

#[test]
fn a_value_that_holds_a_timeout_printed_or_sent_as_json_is_refused() {
    // One level down: a property of the value's type, an element of its array type.
    refused(
        "timers-held",
        &[
            "const t = setTimeout(() => {}, 10); return JSON.stringify({ n: 1, t });",
            "const t = setTimeout(() => {}, 10); const box = { t }; return JSON.stringify(box, null, 2);",
            "const t = setTimeout(() => {}, 10); console.log('timers', [t]); return 1;",
            "const t = setTimeout(() => {}, 10); console.warn({ t }); return 1;",
            "const t = setTimeout(() => {}, 10); return t;",
            "const t = setTimeout(() => {}, 10); return { id: 1, timer: t };",
        ],
        None,
        &[
            (
                0,
                "`JSON.stringify()` of a value that holds a `Timeout` (its property `t`) is not supported: Node throws its circular-structure `TypeError`",
                71,
            ),
            (
                1,
                "`JSON.stringify()` of a value that holds a `Timeout` (its property `t`) is not supported",
                82,
            ),
            (
                2,
                "printing a value that holds a `Timeout` (an element) is not supported: its `util.inspect` form (Node's internal fields) is not reproduced",
                64,
            ),
            (
                3,
                "printing a value that holds a `Timeout` (its property `t`) is not supported",
                56,
            ),
            (
                4,
                "returning a `Timeout` from a route handler (Nest sends it with `JSON.stringify()`) is not supported: Node throws its circular-structure `TypeError`",
                48,
            ),
            (
                5,
                "returning a value that holds a `Timeout` (its property `timer`) from a route handler (Nest sends it with `JSON.stringify()`) is not supported",
                57,
            ),
        ],
    );
}

#[test]
fn a_string_callback_of_the_dom_s_set_timeout_is_refused() {
    refused(
        "timers-dom",
        &["setTimeout('console.log(1)', 10); return 1;"],
        Some("[\"ES2023\", \"DOM\"]"),
        &[(
            0,
            "a string as the callback of `setTimeout()` is not supported: Node refuses it with `ERR_INVALID_ARG_TYPE`",
            16,
        )],
    );
}

/// A copy of directory `from` at `to`.
fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

/// Lays @types/node 26's timer declarations over a copy of the repository's own
/// @types/node in `app`'s `node_modules` (which `"types": ["node"]` resolves first).
/// Since 25.x the timer globals are declared in the top-level `declare global { ... }` of
/// `web-globals/timers.d.ts`, no longer in `declare module "timers" { global { ... } }`.
/// The three files in `fixtures/types-node-26` are 26.6.12's as published (MIT, its
/// LICENSE beside them).
fn types_node_26(app: &Path) {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let types = app.join("node_modules/@types/node");
    copy_dir(&manifest.join("../../node_modules/@types/node"), &types);
    for file in [
        "timers.d.ts",
        "timers/promises.d.ts",
        "web-globals/timers.d.ts",
    ] {
        std::fs::create_dir_all(types.join(file).parent().unwrap()).unwrap();
        std::fs::copy(
            manifest.join("tests/fixtures/types-node-26").join(file),
            types.join(file),
        )
        .unwrap();
    }
    let index = types.join("index.d.ts");
    let text = std::fs::read_to_string(&index).unwrap();
    let reference = "/// <reference path=\"web-globals/timers.d.ts\" />\n";
    if !text.contains(reference) {
        std::fs::write(&index, format!("{reference}{text}")).unwrap();
    }
    let timers = std::fs::read_to_string(types.join("timers.d.ts")).unwrap();
    assert!(
        !timers.contains("function setTimeout"),
        "timers.d.ts still declares the globals"
    );
}

#[test]
fn the_supported_forms_check_where_types_node_26_declares_the_timers() {
    let (ok, stderr) = check_with(
        "timers-types26-supported",
        &module(&SUPPORTED),
        None,
        types_node_26,
    );
    assert!(ok, "{stderr}");
}

#[test]
fn the_refusals_stay_where_types_node_26_declares_the_timers() {
    refused_with(
        "timers-types26-refused",
        &[
            "setTimeout(() => {}, 10, 'x'); return 1;",
            "setInterval(this.tick, 10); return 1;",
            "setImmediate(() => {}); return 1;",
            "const t = setTimeout(() => {}, 10); return +t;",
            "const t = setTimeout(() => {}, 10); console.log(t); return 1;",
            "const t = setTimeout(() => { clearTimeout(t); }, 10); return 1;",
        ],
        None,
        types_node_26,
        &[
            (
                0,
                "arguments of `setTimeout()` after the delay (passed on to the callback) are not supported yet",
                30,
            ),
            (
                1,
                "the callback of `setInterval()` must be an arrow function written here",
                17,
            ),
            (2, "`setImmediate()` is not supported yet", 5),
            (
                3,
                "a `Timeout` used as a number or a string is not supported",
                49,
            ),
            (4, "printing a `Timeout` is not supported", 53),
            (
                5,
                "`t` is read by a function made while its own declaration is computed",
                47,
            ),
        ],
    );
}
