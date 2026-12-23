//! Top-level code of the files Node loads other than the entry file (frontend/lib/handler.mjs
//! `checkModuleStatements`): a statement the binary would not run, and a module-level value
//! nothing translated reads whose computation has an effect or waits, are located NU0004s,
//! since Node runs them when the file loads and the binary computes only the module-level
//! values that translated code reads. The same holds for the static field initializers and
//! `static {}` blocks of the classes those files (the entry file too) define, class
//! expressions inside them included, and for the application's decorators, `extends`
//! expressions, computed member names and enum members: Node runs them when the class or
//! enum is defined. A built-in call is an effect unless it is pure at load time. So is an
//! application decorator that can return a value Node puts in place of what it decorates,
//! and a default of an unread value's binding pattern with an effect.
//!
//! These need Node.js and `npm install` at the repository root (for TypeScript, the
//! `@nestjs/*` type declarations, @nestjs/config, @nestjs/throttler, rxjs and dotenv).

use std::{path::PathBuf, process::Command};

const TSCONFIG: &str = include_str!("fixtures/unsupported-create-options/tsconfig.json");
const MAIN: &str = "import { NestFactory } from '@nestjs/core';\nimport { AppModule } from './app.module';\n\nasync function bootstrap() {\n  const app = await NestFactory.create(AppModule);\n  await app.listen(3000);\n}\nvoid bootstrap();\n";
const TAIL: &str = "at the top level of a file is not supported yet: Node runs it when its file loads, and the binary does not run the module-level statements of files other than the entry file yet";
const AWAIT: &str = "`await` in the initializer of a module-level value is not supported yet: Node waits for it while the file loads (top-level `await` of an ES module), and the binary computes module-level values without waiting";

/// The text of `lines`, one per line (so a line number is an index plus one).
fn lines(lines: &[&str]) -> String {
    lines.iter().map(|line| format!("{line}\n")).collect()
}

/// An `app.module.ts` with `head` first and a controller whose route returns `value`.
fn module(head: &[&str], value: &str) -> String {
    format!(
        "{}import {{ Controller, Get, Module }} from '@nestjs/common';\n\n@Controller()\nexport class C {{\n  @Get()\n  get() {{\n    return {value};\n  }}\n}}\n\n@Module({{ controllers: [C] }})\nexport class AppModule {{}}\n",
        lines(head)
    )
}

/// `nest-ultrafast check` of an app with these files (besides `tsconfig.json` and a
/// default `src/main.ts`, which `files` may replace): success and stderr.
fn check_files(name: &str, files: &[(&str, &str)]) -> (bool, String) {
    let app = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&app);
    let base = [("tsconfig.json", TSCONFIG), ("src/main.ts", MAIN)];
    for (path, text) in base.iter().chain(files) {
        let path = app.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let output = Command::new(env!("CARGO_BIN_EXE_nest-ultrafast"))
        .args(["check", "--app", app.to_str().unwrap()])
        .output()
        .expect("run nest-ultrafast");
    (
        output.status.success(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

/// Exactly these diagnostics: `(code, message, src/<file>:line:column)`.
fn refused(name: &str, files: &[(&str, &str)], expected: &[(&str, String, &str)]) {
    let (ok, stderr) = check_files(name, files);
    assert!(!ok, "{name} was accepted:\n{stderr}");
    for (code, message, at) in expected {
        let found = stderr.lines().enumerate().any(|(i, line)| {
            line == format!("error[{code}]: {message}")
                && stderr
                    .lines()
                    .nth(i + 1)
                    .is_some_and(|next| next.trim() == format!("--> {at}"))
        });
        assert!(found, "{name}: no `{message}` at {at}:\n{stderr}");
    }
    let errors = stderr
        .lines()
        .filter(|line| line.starts_with("error["))
        .count();
    assert_eq!(
        errors,
        expected.len(),
        "{name}: other diagnostics than expected:\n{stderr}"
    );
}

/// An NU0004 for a top-level statement (`kind`) at `at`.
fn statement<'a>(kind: &str, at: &'a str) -> (&'static str, String, &'a str) {
    ("NU0004", format!("{kind} {TAIL}"), at)
}

/// An NU0004 for the static field `name` (`Class.field`) nothing translated reads, whose
/// initializer `what`.
fn unread_static<'a>(name: &str, what: &str, at: &'a str) -> (&'static str, String, &'a str) {
    (
        "NU0004",
        format!(
            "`{name}` is not supported yet: Node computes this static field when the class is defined, which {what}, and the binary computes only the static fields that translated code reads, which `{name}` is not"
        ),
        at,
    )
}

/// An NU0004 for a `static {}` block of `class` whose statements have an effect.
fn static_block<'a>(class: &str, at: &'a str) -> (&'static str, String, &'a str) {
    (
        "NU0004",
        format!(
            "the static block of `{class}` is not supported yet: Node runs it when the class is defined, and the binary does not run static blocks yet"
        ),
        at,
    )
}

/// An NU0004 for the unread module-level value `name` whose computation `what`.
fn unread<'a>(name: &str, what: &str, at: &'a str) -> (&'static str, String, &'a str) {
    (
        "NU0004",
        format!(
            "`{name}` is not supported yet: Node computes it when its file loads, which {what}, and the binary computes only the module-level values that translated code reads, which `{name}` is not"
        ),
        at,
    )
}

#[test]
fn statements_of_other_files_are_refused() {
    let startup = lines(&[
        "import { Logger } from '@nestjs/common';",
        "import { inspect } from 'node:util';",
        "import { of } from 'rxjs';",
        "import { box, setUp } from './values';",
        "",
        "console.log('loading');",
        "process.env.MODE = 'test';",
        "setUp();",
        "Logger.log('loaded', 'Startup');",
        "(() => {",
        "  box.n = 2;",
        "})();",
        "if (box.n > 1) {",
        "  box.n = 3;",
        "}",
        "for (const x of [1, 2]) box.n += x;",
        "try {",
        "  setUp();",
        "} catch {",
        "  box.n = 0;",
        "}",
        "Object.assign(box, { m: 1 });",
        "box.items.push(3);",
        "box.n = 5;",
        "inspect.defaultOptions.depth = 0;",
        "of(1).subscribe();",
        "box.n++;",
        "while (box.n < 0) box.n++;",
        "switch (box.n) {",
        "  default:",
        "    box.n = 1;",
        "}",
        "{",
        "  box.n = 6;",
        "}",
        "export default (() => 1)();",
    ]);
    let values = lines(&[
        "export const list = [1, 2];",
        "export const box: { n: number; m?: number; items: number[] } = { n: 1, items: [] };",
        "export function setUp() {",
        "  return 1;",
        "}",
    ]);
    let app = module(
        &[
            "import './fail';",
            "import './startup';",
            "import { list } from './values';",
        ],
        "{ list }",
    );
    refused(
        "module-statements",
        &[
            ("src/app.module.ts", &app),
            ("src/startup.ts", &startup),
            ("src/values.ts", &values),
            ("src/fail.ts", "throw new Error('boom');\n"),
        ],
        &[
            statement("the `throw` statement", "src/fail.ts:1:1"),
            statement("the call `console.log()`", "src/startup.ts:6:1"),
            statement("the assignment to `process.env.MODE`", "src/startup.ts:7:1"),
            statement("the call `setUp()`", "src/startup.ts:8:1"),
            statement("the call `Logger.log()`", "src/startup.ts:9:1"),
            statement(
                "the call of a function where it is written (`(() => ...)()`)",
                "src/startup.ts:10:1",
            ),
            statement("the `if` statement", "src/startup.ts:13:1"),
            statement("the `for...of` loop", "src/startup.ts:16:1"),
            statement("the `try` statement", "src/startup.ts:17:1"),
            statement("the call `Object.assign()`", "src/startup.ts:22:1"),
            statement("the call `box.items.push()`", "src/startup.ts:23:1"),
            statement("the assignment to `box.n`", "src/startup.ts:24:1"),
            statement(
                "the assignment to `inspect.defaultOptions.depth`",
                "src/startup.ts:25:1",
            ),
            statement("the call `of(1).subscribe()`", "src/startup.ts:26:1"),
            statement("the update of `box.n`", "src/startup.ts:27:1"),
            statement("the `while` loop", "src/startup.ts:28:1"),
            statement("the `switch` statement", "src/startup.ts:29:1"),
            statement("the block", "src/startup.ts:33:1"),
            (
                "NU0004",
                "`export default` of a value whose computation calls a function where it is written is not supported yet: Node runs it when its file loads, and the binary does not run the module-level statements of files other than the entry file yet".to_owned(),
                "src/startup.ts:36:16",
            ),
        ],
    );
}

#[test]
fn unread_values_with_effects_are_refused() {
    let values = lines(&[
        "import { Logger } from '@nestjs/common';",
        "import { of } from 'rxjs';",
        "",
        "export const list = [1, 2];",
        "export class Counter {}",
        "function make() {",
        "  return 1;",
        "}",
        "const made = make();",
        "const counter = new Counter();",
        "const printed = console.log('x');",
        "const logger = new Logger('Values');",
        "const logged = logger.log('x');",
        "const warned = process.emitWarning('w');",
        "const once = (() => 1)();",
        "let total = (list[0] = 3);",
        "const nested = { at: make() };",
        "const cwd = process.cwd();",
        "const frozen = Object.freeze({ a: 1 });",
        "const observable = of(1);",
        "const later = () => console.log('x');",
        "export const read = make();",
    ]);
    let app = module(
        &["import { list, read } from './values';"],
        "{ list, read }",
    );
    refused(
        "module-statements-unread",
        &[("src/app.module.ts", &app), ("src/values.ts", &values)],
        &[
            unread(
                "made",
                "calls `make()` of the application",
                "src/values.ts:9:14",
            ),
            unread(
                "counter",
                "creates `Counter` of the application",
                "src/values.ts:10:17",
            ),
            unread("printed", "calls `console.log()`", "src/values.ts:11:17"),
            unread(
                "logged",
                "calls `logger.log()` of Nest's `Logger`",
                "src/values.ts:13:16",
            ),
            unread(
                "warned",
                "calls `process.emitWarning()`",
                "src/values.ts:14:16",
            ),
            unread(
                "once",
                "calls a function where it is written",
                "src/values.ts:15:14",
            ),
            unread("total", "assigns `list[0]`", "src/values.ts:16:14"),
            unread(
                "nested",
                "calls `make()` of the application",
                "src/values.ts:17:22",
            ),
        ],
    );
}

#[test]
fn values_that_refused_code_names_wait_for_that_code() {
    // With a diagnostic already (`**`), `named` may be read by the code that was refused:
    // it is reported once that code compiles; `lone` is named nowhere and is reported.
    let values = lines(&[
        "export const list = [1, 2];",
        "export function make() {",
        "  return 1;",
        "}",
        "export const named = make();",
        "const lone = make();",
    ]);
    let app = module(
        &["import { list, named } from './values';"],
        "{ list, power: named ** 2 }",
    );
    refused(
        "module-statements-named",
        &[("src/app.module.ts", &app), ("src/values.ts", &values)],
        &[
            (
                "NU0004",
                "the `**` operator is not supported yet".to_owned(),
                "src/app.module.ts:8:33",
            ),
            unread(
                "lone",
                "calls `make()` of the application",
                "src/values.ts:6:14",
            ),
        ],
    );
}

#[test]
fn await_in_module_level_values_is_refused() {
    // An ES module: `ready` is read by the route (before, lowering failed on it without a
    // location), `unread` and `wrapped` are not, and the last one is a statement.
    let values = lines(&[
        "export const list = [1];",
        "export const ready = await Promise.resolve(1);",
        "const unread = await Promise.resolve(2);",
        "await Promise.resolve(3);",
        "export const wrapped = { value: await Promise.resolve(4) };",
    ]);
    let app = module(
        &["import { list, ready } from './values.js';"],
        "{ list, ready }",
    );
    refused(
        "module-statements-await",
        &[
            ("package.json", "{ \"type\": \"module\" }\n"),
            (
                "src/main.ts",
                &MAIN.replace("'./app.module'", "'./app.module.js'"),
            ),
            ("src/app.module.ts", &app),
            ("src/values.ts", &values),
        ],
        &[
            ("NU0004", AWAIT.to_owned(), "src/values.ts:2:22"),
            ("NU0004", AWAIT.to_owned(), "src/values.ts:3:16"),
            statement("the `await` of `Promise.resolve(3)`", "src/values.ts:4:1"),
            ("NU0004", AWAIT.to_owned(), "src/values.ts:5:33"),
        ],
    );
}

#[test]
fn declarations_entry_code_and_values_without_effects_check() {
    // The entry file's top level runs as code; other files hold only what needs no run
    // (declarations, types, imports, a `registerAs()` default export, unread values without
    // effects, expressions without effects); `cli.ts` is never loaded. The route returns
    // shorthand properties of an imported and a local module-level `const`.
    let app = lines(&[
        "import { Controller, Get, Module } from '@nestjs/common';",
        "import { ConfigModule } from '@nestjs/config';",
        "import appConfig from './app.config';",
        "import './defaults';",
        "import { list, Kind } from './values';",
        "",
        "const local = 'here';",
        "",
        "@Controller()",
        "export class C {",
        "  @Get()",
        "  get() {",
        "    return { list, local, kind: Kind.A };",
        "  }",
        "}",
        "",
        "@Module({ imports: [ConfigModule.forRoot({ load: [appConfig] })], controllers: [C] })",
        "export class AppModule {}",
    ]);
    let values = lines(&[
        "'use strict';",
        "import { Logger } from '@nestjs/common';",
        "import { of } from 'rxjs';",
        "",
        "export type Id = number;",
        "export interface Named {",
        "  name: string;",
        "}",
        "declare const injected: number;",
        "declare global {",
        "  var seen: number | undefined;",
        "}",
        "export namespace Shapes {",
        "  export type Square = { side: number };",
        "}",
        "export function twice(n: number) {",
        "  return n * 2;",
        "}",
        "export class Box {}",
        "export enum Kind {",
        "  A = 'a',",
        "}",
        "export const list = [1, 2];",
        "const frozen = Object.freeze({ a: 1 });",
        "const cwd = process.cwd();",
        "const logger = new Logger('Values');",
        "const observable = of(1);",
        "const later = () => console.log('x');",
        "void frozen;",
        "frozen;",
    ]);
    let main = format!("console.log('starting');\n{MAIN}");
    let (ok, stderr) = check_files(
        "module-statements-supported",
        &[
            ("src/main.ts", &main),
            ("src/app.module.ts", &app),
            ("src/values.ts", &values),
            (
                "src/app.config.ts",
                &lines(&[
                    "import { registerAs } from '@nestjs/config';",
                    "",
                    "export default registerAs('app', () => ({ port: 3000 }));",
                ]),
            ),
            ("src/defaults.ts", "export default { size: 2 };\n"),
            ("src/cli.ts", "console.log('cli');\nprocess.exit(0);\n"),
        ],
    );
    assert!(ok, "{stderr}");
}

#[test]
fn diagnostics_of_other_checks_are_not_repeated() {
    // dotenv's loads (NU0006) and a registered package's top-level call (NU0010) hold the
    // diagnostic of their statement or value.
    let startup = lines(&[
        "import * as dotenv from 'dotenv';",
        "import { ThrottlerModule } from '@nestjs/throttler';",
        "",
        "dotenv.config();",
        "if (process.env.X) dotenv.config();",
        "ThrottlerModule.forRoot([]);",
        "export const loaded = dotenv.config();",
    ]);
    let app = module(&["import './startup';", "const list = [1];"], "{ list }");
    let loads = "`dotenv.config()` is not supported yet: it loads env files into `process.env`, and the binary does not run dotenv; env files are loaded by `ConfigModule.forRoot()` of @nestjs/config, before any code of the application";
    refused(
        "module-statements-once",
        &[("src/app.module.ts", &app), ("src/startup.ts", &startup)],
        &[
            (
                "NU0010",
                "`ThrottlerModule.forRoot()` of @nestjs/throttler at the top level of a file is not supported yet".to_owned(),
                "src/startup.ts:6:1",
            ),
            ("NU0006", loads.to_owned(), "src/startup.ts:4:1"),
            ("NU0006", loads.to_owned(), "src/startup.ts:5:20"),
            ("NU0006", loads.to_owned(), "src/startup.ts:7:23"),
        ],
    );
}

#[test]
fn commonjs_exports_of_a_js_file_are_read_like_export_default() {
    // `module.exports = { ... }` exports (nothing to run); a value computed by the
    // application's code is refused, and so is an assignment to another object.
    let tsconfig = TSCONFIG.replace(
        "\"strict\": true",
        "\"strict\": true,\n    \"allowJs\": true",
    );
    let app = module(
        &[
            "import csv from './csv.cjs';",
            "void csv;",
            "const list = [1];",
        ],
        "{ list }",
    );
    refused(
        "module-statements-commonjs",
        &[
            ("tsconfig.json", &tsconfig),
            ("src/app.module.ts", &app),
            (
                "src/csv.cjs",
                &lines(&[
                    "function parse() {",
                    "  return 1;",
                    "}",
                    "module.exports = { parse, COLUMNS: ['a'] };",
                    "module.exports.extra = parse();",
                    "exports.more = 2;",
                    "const holder = { exports: {} };",
                    "holder.exports = 3;",
                ]),
            ),
        ],
        &[
            (
                "NU0004",
                "`module.exports.extra` of a value whose computation calls `parse()` of the application is not supported yet: Node runs it when its file loads, and the binary does not run the module-level statements of files other than the entry file yet".to_owned(),
                "src/csv.cjs:5:24",
            ),
            statement("the assignment to `holder.exports`", "src/csv.cjs:8:1"),
        ],
    );
}

#[test]
fn files_of_a_preserve_project_are_in_the_load_order() {
    // `module: preserve` keeps the `import`s (an ES module): the files the entry file's
    // imports reach are checked, also a script (`import './script'`, no exports).
    let tsconfig = TSCONFIG
        .replace("\"module\": \"nodenext\"", "\"module\": \"preserve\"")
        .replace(
            "\"moduleResolution\": \"nodenext\"",
            "\"moduleResolution\": \"bundler\"",
        );
    let app = module(
        &["import './script';", "import { list } from './values';"],
        "{ list }",
    );
    refused(
        "module-statements-preserve",
        &[
            ("package.json", "{ \"type\": \"module\" }\n"),
            ("tsconfig.json", &tsconfig),
            ("src/app.module.ts", &app),
            (
                "src/values.ts",
                "export const list = [1];\nconsole.log('values');\n",
            ),
            ("src/script.ts", "console.log('script');\n"),
        ],
        &[
            statement("the call `console.log()`", "src/values.ts:2:1"),
            statement("the call `console.log()`", "src/script.ts:1:1"),
        ],
    );
}

/// `src/app.module.ts` of the statics tests: a controller whose route reads `Plain.X`,
/// `Plain.Y` and `Plain.read`, and the provider `Svc`.
fn statics_module() -> String {
    lines(&[
        "import { Controller, Get, Module } from '@nestjs/common';",
        "import { Plain } from './statics';",
        "import { Svc } from './svc';",
        "",
        "@Controller()",
        "export class C {",
        "  @Get()",
        "  get() {",
        "    return { x: Plain.X, y: Plain.Y, read: Plain.read };",
        "  }",
        "}",
        "",
        "@Module({ controllers: [C], providers: [Svc] })",
        "export class AppModule {}",
    ])
}

/// Static fields without effects, one translated code reads, and blocks without effects.
const PURE_STATICS: [&str; 18] = [
    "  static readonly X = 'x';",
    "  static Y = [1, 2];",
    "  static Z = Reflector.createDecorator<string>();",
    "  static instance = new Logger('Plain');",
    "  static handler = () => console.log('later');",
    "  static read = note('read');",
    "  static create() {",
    "    return 1;",
    "  }",
    "  static {}",
    "  static {",
    "    const local = [1];",
    "    void local;",
    "  }",
    "}",
    "export function make() {",
    "  return class {",
    "    static inner = note('inner');",
];

/// `src/statics.ts`: `Plain` with `PURE_STATICS`, after `effects` (from line 8 on).
fn statics_file(effects: &[&str], tail: &[&str]) -> String {
    let head = [
        "import { Logger } from '@nestjs/common';",
        "import { Reflector } from '@nestjs/core';",
        "",
        "export function note(text: string): string {",
        "  return text;",
        "}",
        "export class Box {}",
        "export class Plain {",
    ];
    let all: Vec<&str> = head
        .iter()
        .chain(effects)
        .chain(PURE_STATICS.iter())
        .chain(["  };", "}"].iter())
        .chain(tail)
        .copied()
        .collect();
    lines(&all)
}

#[test]
fn static_fields_and_blocks_with_effects_are_refused() {
    // Node computes every static field and runs every `static {}` block when the class is
    // defined: those with an effect that nothing translated reads are refused, in every
    // class a loaded file defines (provider, class expression, `export default class`, the
    // entry file's). The provider's block keeps its class-member diagnostic (NU0007) only.
    let statics = statics_file(
        &[
            "  static log = console.log('Plain.log');",
            "  static env = (process.env.STATIC_SET = 'yes');",
            "  static noted = note('noted');",
            "  static logged = Logger.log('Plain', 'Static');",
            "  static box = new Box();",
            "  static once = (() => 1)();",
            "  static first = new this();",
            "  static second = this.create();",
            "  static #hidden = Plain.create();",
            "  static {",
            "    console.log('block');",
            "  }",
        ],
        &[
            "export const Expr = class {",
            "  static hit = note('Expr');",
            "};",
            "export default class {",
            "  static d = console.info('default');",
            "}",
        ],
    );
    let svc = lines(&[
        "import { Injectable } from '@nestjs/common';",
        "import { note } from './statics';",
        "",
        "@Injectable()",
        "export class Svc {",
        "  static count = note('count');",
        "  static {",
        "    note('block');",
        "  }",
        "}",
    ]);
    let main = MAIN.replace(
        "\nasync function",
        "\nclass Entry {\n  static started = console.log('started');\n}\n\nasync function",
    );
    refused(
        "module-statements-statics",
        &[
            ("src/main.ts", &main),
            ("src/app.module.ts", &statics_module()),
            ("src/statics.ts", &statics),
            ("src/svc.ts", &svc),
        ],
        &[
            unread_static("Plain.log", "calls `console.log()`", "src/statics.ts:9:16"),
            unread_static(
                "Plain.env",
                "assigns `process.env.STATIC_SET`",
                "src/statics.ts:10:17",
            ),
            unread_static(
                "Plain.noted",
                "calls `note()` of the application",
                "src/statics.ts:11:18",
            ),
            unread_static(
                "Plain.logged",
                "calls `Logger.log()` of Nest's `Logger`",
                "src/statics.ts:12:19",
            ),
            unread_static(
                "Plain.box",
                "creates `Box` of the application",
                "src/statics.ts:13:16",
            ),
            unread_static(
                "Plain.once",
                "calls a function where it is written",
                "src/statics.ts:14:17",
            ),
            unread_static(
                "Plain.first",
                "creates `this` (an instance of the class)",
                "src/statics.ts:15:18",
            ),
            unread_static(
                "Plain.second",
                "calls `this.create()` of the application",
                "src/statics.ts:16:19",
            ),
            unread_static(
                "Plain.#hidden",
                "calls `Plain.create()` of the application",
                "src/statics.ts:17:20",
            ),
            static_block("Plain", "src/statics.ts:18:3"),
            unread_static(
                "Expr.hit",
                "calls `note()` of the application",
                "src/statics.ts:42:16",
            ),
            unread_static("default.d", "calls `console.info()`", "src/statics.ts:45:14"),
            unread_static(
                "Svc.count",
                "calls `note()` of the application",
                "src/svc.ts:6:18",
            ),
            (
                "NU0007",
                "only fields, methods, getters, static fields and methods and a constructor are supported in classes yet".to_owned(),
                "src/svc.ts:7:3",
            ),
            unread_static("Entry.started", "calls `console.log()`", "src/main.ts:5:20"),
        ],
    );
}

#[test]
fn statics_that_refused_code_names_wait_for_that_code() {
    // With a diagnostic already (`**`), `Plain.named` may be read by the refused code: it
    // is reported once that code compiles; `Plain.lone` is named nowhere and is reported.
    let statics = lines(&[
        "export function make() {",
        "  return 1;",
        "}",
        "export class Plain {",
        "  static named = make();",
        "  static lone = make();",
        "}",
    ]);
    let app = module(
        &["import { Plain } from './statics';"],
        "{ power: Plain.named ** 2 }",
    );
    refused(
        "module-statements-statics-named",
        &[("src/app.module.ts", &app), ("src/statics.ts", &statics)],
        &[
            (
                "NU0004",
                "the `**` operator is not supported yet".to_owned(),
                "src/app.module.ts:8:33",
            ),
            unread_static(
                "Plain.lone",
                "calls `make()` of the application",
                "src/statics.ts:6:17",
            ),
        ],
    );
}

#[test]
fn statics_without_effects_and_read_statics_check() {
    // Pure static fields, a static field the route reads (computed like a module-level
    // value), blocks without effects, a class made inside a function (defined when it is
    // called) and the entry file's class with a pure static field and an empty block.
    let svc = lines(&[
        "import { Injectable } from '@nestjs/common';",
        "",
        "@Injectable()",
        "export class Svc {",
        "  static readonly NAME = 'svc';",
        "}",
    ]);
    let main = MAIN.replace(
        "\nasync function",
        "\nclass Entry {\n  static readonly A = 'entry';\n  static {}\n}\n\nasync function",
    );
    let (ok, stderr) = check_files(
        "module-statements-statics-supported",
        &[
            ("src/main.ts", &main),
            ("src/app.module.ts", &statics_module()),
            ("src/statics.ts", &statics_file(&[], &[])),
            ("src/svc.ts", &svc),
        ],
    );
    assert!(ok, "{stderr}");
}

/// An NU0004 for the decorator `text` (`@X()`) of `class` whose code `what`.
fn decorator<'a>(
    text: &str,
    class: &str,
    what: &str,
    at: &'a str,
) -> (&'static str, String, &'a str) {
    (
        "NU0004",
        format!(
            "`{text}` is not supported yet: Node calls this decorator when `{class}` is defined, which {what}, and the binary does not run the code of the application's decorators: it reads the metadata of Nest's decorators and of those made with `SetMetadata()`, `applyDecorators()`, `createParamDecorator()` or `Reflector.createDecorator()`"
        ),
        at,
    )
}

/// An NU0004 for a part (`part`: the `extends` clause, a computed name) of a class
/// definition whose computation `what`.
fn class_part<'a>(part: &str, what: &str, at: &'a str) -> (&'static str, String, &'a str) {
    (
        "NU0004",
        format!(
            "{part} is not supported yet: Node computes it when the class is defined, which {what}, and the binary does not run it"
        ),
        at,
    )
}

#[test]
fn built_in_calls_with_effects_in_unread_values_are_refused() {
    // A built-in of JavaScript or Node is an effect unless it changes nothing outside the
    // value it returns (builtins.mjs `isLoadTimePure`): a mutation of a value the same
    // computation made (`Object.assign({}, ..)`, `[3, 1, 2].sort()`, a `reduce` into `{}`,
    // a callback's own variables) is not one, and the functions `map()`/`forEach()` call
    // are load-time code. The values after `pushed` check.
    let values = lines(&[
        "import { join } from 'node:path';",
        "",
        "export const list = [1, 2, 3];",
        "const defaults = { retries: 1 };",
        "const settings = Object.assign(defaults, { retries: 3 });",
        "const n = list.push(4);",
        "const patched = Object.assign(process.env, { MODE: 'patched' });",
        "const defined = Object.defineProperty(defaults, 'x', { value: 1 });",
        "const set = Reflect.set(defaults, 'y', 2);",
        "const registry = new Map<string, number>();",
        "const added = registry.set('a', 1);",
        "const each = [1, 2].forEach((x) => console.log(x));",
        "const later = Promise.resolve().then(() => 1);",
        "export function double(x: number) {",
        "  return x * 2;",
        "}",
        "const doubled = list.map(double);",
        "const pushed = list.map((x) => list.push(x));",
        "const keys = Object.keys({ a: 1 }).map((k) => k.toUpperCase()).sort();",
        "const merged = Object.assign({}, defaults, { z: 1 });",
        "const sorted = [3, 1, 2].sort((a, b) => a - b);",
        "const byKey = list.reduce((acc: Record<string, number>, x) => {",
        "  acc[String(x)] = x;",
        "  return acc;",
        "}, {});",
        "const map = new Map([['a', 1]]).set('b', 2);",
        "const copy = JSON.parse(JSON.stringify({ a: 1 }));",
        "const parts = 'a,b'.split(',').filter(Boolean);",
        "const unique = new Set(list);",
        "const top = Math.max(...list) + parseInt('3', 10);",
        "const raw = String.raw`x${1}`;",
        "const local = list.map((x) => {",
        "  let y = x;",
        "  y += 1;",
        "  const box: { v?: number } = {};",
        "  box.v = y;",
        "  return box;",
        "});",
        "const joined = join('a', 'b');",
        "const frozen = Object.freeze({ a: 1 });",
    ]);
    let app = module(&["import { list } from './values';"], "{ list }");
    refused(
        "module-statements-builtins",
        &[("src/app.module.ts", &app), ("src/values.ts", &values)],
        &[
            unread("settings", "calls `Object.assign()`", "src/values.ts:5:18"),
            unread("n", "calls `list.push()`", "src/values.ts:6:11"),
            unread("patched", "calls `Object.assign()`", "src/values.ts:7:17"),
            unread(
                "defined",
                "calls `Object.defineProperty()`",
                "src/values.ts:8:17",
            ),
            unread("set", "calls `Reflect.set()`", "src/values.ts:9:13"),
            unread("added", "calls `registry.set()`", "src/values.ts:11:15"),
            unread("each", "calls `console.log()`", "src/values.ts:12:36"),
            unread(
                "later",
                "calls `Promise.resolve().then()`",
                "src/values.ts:13:15",
            ),
            unread(
                "doubled",
                "calls `double()` of the application (through `list.map()`)",
                "src/values.ts:17:26",
            ),
            unread("pushed", "calls `list.push()`", "src/values.ts:18:32"),
        ],
    );
}

#[test]
fn tagged_templates_of_application_functions_are_refused() {
    // `tag`x`` calls `tag()`; `String.raw` is a pure built-in.
    let tagged = lines(&[
        "export const list = [1];",
        "export function tag(strings: TemplateStringsArray, ...values: unknown[]) {",
        "  console.log('tag', strings[0], values.length);",
        "  return strings.join('');",
        "}",
        "const tagged = tag`x${1}`;",
        "const raw = String.raw`y${2}`;",
    ]);
    let app = module(&["import { list } from './tagged';"], "{ list }");
    refused(
        "module-statements-tagged",
        &[("src/app.module.ts", &app), ("src/tagged.ts", &tagged)],
        &[unread(
            "tagged",
            "calls `tag()` of the application (the tag of a template)",
            "src/tagged.ts:6:16",
        )],
    );
}

#[test]
fn functions_that_values_only_define_check() {
    // The methods, getters, setters, arrows and function expressions of an object literal
    // run when they are called, not when the file loads (an unread value and an
    // `export default`).
    let helpers = lines(&[
        "export const list = [1];",
        "export const helpers = {",
        "  hello() {",
        "    console.log('hello');",
        "  },",
        "  get value() {",
        "    console.log('get');",
        "    return 1;",
        "  },",
        "  set value(v: number) {",
        "    console.log('set', v);",
        "  },",
        "  arrow: () => console.log('arrow'),",
        "  fn: function () {",
        "    process.env.X = '1';",
        "  },",
        "};",
    ]);
    let app = module(
        &["import './defaults';", "import { list } from './helpers';"],
        "{ list }",
    );
    let (ok, stderr) = check_files(
        "module-statements-defined-functions",
        &[
            ("src/app.module.ts", &app),
            ("src/helpers.ts", &helpers),
            (
                "src/defaults.ts",
                "export default {\n  greet() {\n    console.log('hi');\n  },\n};\n",
            ),
        ],
    );
    assert!(ok, "{stderr}");
}

#[test]
fn classes_defined_inside_class_definitions_are_checked() {
    // A class expression in a static initializer or a `static {}` block is defined with
    // its class; one a function returns is defined when the function is called.
    let nested = lines(&[
        "export function note(text: string): string {",
        "  console.log(text);",
        "  return text;",
        "}",
        "export const list = [1];",
        "export class Outer {",
        "  static Inner = class {",
        "    static {",
        "      note('inner block');",
        "    }",
        "    static field = note('inner field');",
        "  };",
        "  static {",
        "    const Local = class {",
        "      static hit = note('in block');",
        "    };",
        "    void Local;",
        "  }",
        "  static Pure = class {",
        "    static {}",
        "    static readonly x = 1;",
        "  };",
        "}",
        "export function make() {",
        "  return class {",
        "    static later = note('later');",
        "  };",
        "}",
    ]);
    let app = module(&["import { list } from './nested';"], "{ list }");
    refused(
        "module-statements-nested-classes",
        &[("src/app.module.ts", &app), ("src/nested.ts", &nested)],
        &[
            static_block("Inner", "src/nested.ts:8:5"),
            unread_static(
                "Inner.field",
                "calls `note()` of the application",
                "src/nested.ts:11:20",
            ),
            unread_static(
                "Local.hit",
                "calls `note()` of the application",
                "src/nested.ts:15:20",
            ),
        ],
    );
}

#[test]
fn decorators_extends_and_computed_names_with_effects_are_refused() {
    // Node runs the application's decorators (factory, returned decorator, the functions
    // they call), `extends` expressions, computed member names and enum members when the
    // class or enum is defined. Decorators that only return or apply package decorators
    // (`Tag`, `Both`, `Marked` changing a value it made, `Applied`, `Listed`), an argument and a base
    // computed by functions without effects (`Quiet`) and a class a function defines check.
    let decorators = lines(&[
        "import { applyDecorators, SetMetadata } from '@nestjs/common';",
        "",
        "export const registry: Function[] = [];",
        "export function Handler(name: string) {",
        "  return (target: Function) => {",
        "    registry.push(target);",
        "  };",
        "}",
        "export function Env(): ClassDecorator {",
        "  process.env.MODE = 'decorated';",
        "  return () => undefined;",
        "}",
        "export function Logged(target: object, key: string) {",
        "  console.log('decorating', key);",
        "}",
        "export function Track(): ParameterDecorator {",
        "  return () => {",
        "    registry.push(Track);",
        "  };",
        "}",
        "export function mixin() {",
        "  console.log('mixin');",
        "  return class {};",
        "}",
        "export function key(): string {",
        "  console.log('key');",
        "  return 'k';",
        "}",
        "export function n(): number {",
        "  console.log('n');",
        "  return 1;",
        "}",
        "export const Tag = (name: string) => SetMetadata('tag', name);",
        "export const Both = (name: string) => applyDecorators(Tag(name), SetMetadata('both', true));",
        "export function Marked(): ClassDecorator {",
        "  const value = { at: 1 };",
        "  value.at = 2;",
        "  return SetMetadata('marked', value);",
        "}",
        "export function Wrapped() {",
        "  return Handler('wrapped');",
        "}",
        "@Handler('created')",
        "export class OnCreated {}",
        "@Env()",
        "export class Configured {}",
        "export class Members {",
        "  @Logged",
        "  field = 1;",
        "  method(@Track() value: number) {",
        "    return value;",
        "  }",
        "}",
        "export class Ext extends mixin() {}",
        "export class Keys {",
        "  [key()]() {",
        "    return 1;",
        "  }",
        "}",
        "export enum E {",
        "  A = n(),",
        "  B = 2,",
        "}",
        "@Tag('a')",
        "@Both('b')",
        "@Marked()",
        "export class Pure {}",
        "@Wrapped()",
        "export class Indirect {}",
        "export function make() {",
        "  @Handler('later')",
        "  class Later {}",
        "  return Later;",
        "}",
        "export function Applied(): ClassDecorator {",
        "  return (target) => {",
        "    SetMetadata('applied', true)(target);",
        "    const mark = SetMetadata('local', true);",
        "    mark(target);",
        "  };",
        "}",
        "export function describe(prefix: string) {",
        "  return (value: string) => `${prefix}: ${value}`;",
        "}",
        "export function Described(text: (value: string) => string): ClassDecorator {",
        "  return SetMetadata('described', text);",
        "}",
        "export function plain() {",
        "  return class {};",
        "}",
        "export function Listed(): ClassDecorator {",
        "  return (target) => {",
        "    [SetMetadata('a', 1), SetMetadata('b', 2)].forEach((apply) => apply(target));",
        "  };",
        "}",
        "@Applied()",
        "@Described(describe('x'))",
        "@Listed()",
        "export class Quiet extends plain() {}",
    ]);
    let app = module(
        &["import { registry } from './decorators';"],
        "{ handlers: registry.length }",
    );
    let what = "calls `registry.push()`";
    refused(
        "module-statements-decorators",
        &[("src/app.module.ts", &app), ("src/decorators.ts", &decorators)],
        &[
            (
                "NU0004",
                "`E.A` is not supported yet: Node computes this enum member when its file loads, which calls `console.log()`, and the binary computes only the members of an enum that are constants".to_owned(),
                "src/decorators.ts:61:7",
            ),
            decorator("@Handler()", "OnCreated", what, "src/decorators.ts:43:1"),
            decorator(
                "@Env()",
                "Configured",
                "assigns `process.env.MODE`",
                "src/decorators.ts:45:1",
            ),
            decorator(
                "@Logged",
                "Members",
                "calls `console.log()`",
                "src/decorators.ts:48:3",
            ),
            decorator("@Track()", "Members", what, "src/decorators.ts:50:10"),
            class_part(
                "the `extends` clause of `Ext`",
                "calls `console.log()`",
                "src/decorators.ts:54:26",
            ),
            class_part(
                "the computed name `[key()]` of `Keys`",
                "calls `console.log()`",
                "src/decorators.ts:56:4",
            ),
            decorator("@Wrapped()", "Indirect", what, "src/decorators.ts:68:1"),
        ],
    );
}

/// An NU0004 for the package decorator `text` (`@X()`) of `class` whose arguments or
/// application `what`.
fn package_decorator<'a>(
    text: &str,
    class: &str,
    what: &str,
    at: &'a str,
) -> (&'static str, String, &'a str) {
    (
        "NU0004",
        format!(
            "`{text}` is not supported yet: Node computes and applies this decorator of a package when `{class}` is defined, which {what}, and the binary does not run that code then: of a package's decorators it computes only the arguments it translates, when the application starts"
        ),
        at,
    )
}

/// The `src/shared.ts` of the default-deny tests: an object the route returns.
const SHARED: &str = "export const shared: { a: number; z?: number; label?: string } = { a: 1 };\n";

#[test]
fn every_assignment_operator_is_an_effect() {
    // Compound and logical assignments (`*=`, `||=`, `??=`, `|=`, `**=`, `>>>=`) change
    // what they assign like `=`, in unread values, callbacks, statements, enum members,
    // static fields and decorators; `||=`/`??=` only when the value is falsy or nullish.
    let side = lines(&[
        "import { shared } from './shared';",
        "export const x = 1;",
        "const v = (shared.a *= 2);",
        "const w = (shared.z ||= 7);",
        "const u = (shared.label ??= 'x');",
        "const e = (process.env.MODE ??= 'patched');",
        "const b = (shared.a |= 4);",
        "const r = [1].forEach(() => { shared.a *= 2; });",
        "shared.a *= 2;",
        "export enum Flags { A = (shared.a |= 1) }",
        "export class S { static x = (shared.a *= 2); }",
        "const n = (shared.a **= 2);",
        "const s = (shared.a >>>= 1);",
    ]);
    let stats = lines(&[
        "export const stats: { n: number; label?: string } = { n: 1 };",
        "export function Twice(): ClassDecorator { return () => { stats.n *= 2; }; }",
        "export function Label(name: string): ClassDecorator { return () => { stats.label ??= name; }; }",
    ]);
    let handlers = lines(&[
        "import { Twice, Label } from './stats';",
        "@Twice()",
        "export class A {}",
        "@Label('x')",
        "export class B {}",
    ]);
    let app = module(
        &[
            "import { shared } from './shared';",
            "import './side';",
            "import './handlers';",
            "import { stats } from './stats';",
        ],
        "{ shared, stats }",
    );
    refused(
        "module-statements-compound",
        &[
            ("src/app.module.ts", &app),
            ("src/shared.ts", SHARED),
            ("src/side.ts", &side),
            ("src/stats.ts", &stats),
            ("src/handlers.ts", &handlers),
        ],
        &[
            unread("v", "assigns `shared.a`", "src/side.ts:3:12"),
            unread("w", "can assign `shared.z` (`||=`)", "src/side.ts:4:12"),
            unread("u", "can assign `shared.label` (`??=`)", "src/side.ts:5:12"),
            unread(
                "e",
                "can assign `process.env.MODE` (`??=`)",
                "src/side.ts:6:12",
            ),
            unread("b", "assigns `shared.a`", "src/side.ts:7:12"),
            unread("r", "assigns `shared.a`", "src/side.ts:8:31"),
            statement("the assignment to `shared.a`", "src/side.ts:9:1"),
            (
                "NU0004",
                "`Flags.A` is not supported yet: Node computes this enum member when its file loads, which assigns `shared.a`, and the binary computes only the members of an enum that are constants".to_owned(),
                "src/side.ts:10:26",
            ),
            unread_static("S.x", "assigns `shared.a`", "src/side.ts:11:30"),
            unread("n", "assigns `shared.a`", "src/side.ts:12:12"),
            unread("s", "assigns `shared.a`", "src/side.ts:13:12"),
            decorator("@Twice()", "A", "assigns `stats.n`", "src/handlers.ts:2:1"),
            decorator(
                "@Label()",
                "B",
                "can assign `stats.label` (`??=`)",
                "src/handlers.ts:4:1",
            ),
        ],
    );
}

#[test]
fn callees_resolve_through_aliases_destructuring_and_callbacks() {
    // A callee is what its symbol holds: a destructured built-in (`const { assign } =
    // Object`), an alias of `console.log`, an element of the array a callback iterates, a
    // comma expression; each is named as what it calls.
    let side = lines(&[
        "import { shared } from './shared';",
        "export const x = 1;",
        "const { assign, freeze } = Object;",
        "const { log } = console;",
        "export const s = assign(shared, { a: 3 });",
        "const f = freeze(shared);",
        "const r = log('x');",
        "const each = [console.log].forEach((fn) => fn('x'));",
        "const env = assign(process.env, { MODE: 'patched' });",
        "const alias = console.log;",
        "const viaAlias = alias('y');",
        "const comma = (0, Object.assign)(shared, { a: 4 });",
        "const viaElement = [1].map((n) => [console.log][0](n));",
        "const fns = [() => console.log('a')];",
        "const called = fns.forEach((fn) => fn());",
        "declare const untyped: any;",
        "const viaAny = untyped.run();",
    ]);
    let app = module(
        &["import { shared } from './shared';", "import './side';"],
        "shared",
    );
    refused(
        "module-statements-callees",
        &[
            ("src/app.module.ts", &app),
            ("src/shared.ts", SHARED),
            ("src/side.ts", &side),
        ],
        &[
            unread("s", "calls `Object.assign()`", "src/side.ts:5:18"),
            unread("f", "calls `Object.freeze()`", "src/side.ts:6:11"),
            unread("r", "calls `console.log()`", "src/side.ts:7:11"),
            unread("each", "calls `console.log()`", "src/side.ts:8:44"),
            unread("env", "calls `Object.assign()`", "src/side.ts:9:13"),
            unread("viaAlias", "calls `console.log()`", "src/side.ts:11:18"),
            unread("comma", "calls `Object.assign()`", "src/side.ts:12:15"),
            unread("viaElement", "calls `console.log()`", "src/side.ts:13:35"),
            unread(
                "called",
                "calls `fn()` of the application",
                "src/side.ts:15:36",
            ),
            unread(
                "viaAny",
                "calls `untyped.run()` (the binary cannot tell that this has no effect)",
                "src/side.ts:17:16",
            ),
        ],
    );
}

#[test]
fn application_decorators_resolve_through_aliases_and_apply_decorators() {
    // The application's decorator reached through a `const`, an object literal's property,
    // destructuring or a conditional is followed like the function itself, and so are the
    // decorators `applyDecorators()` applies (by call or by reference, also used directly).
    let registry = lines(&[
        "import { applyDecorators, SetMetadata } from '@nestjs/common';",
        "export const registry: string[] = [];",
        "export function Handler(n: string): ClassDecorator { return () => { registry.push(n); }; }",
        "export function Mark(): ClassDecorator { process.env.MODE = 'decorated'; return () => undefined; }",
        "export const decorators = { handler: Handler };",
        "export const Combo = (n: string) => applyDecorators(Handler(n), SetMetadata('k', n));",
        "export const Register: ClassDecorator = (t) => { registry.push(t.name); };",
        "export const ByRef = () => applyDecorators(Register, SetMetadata('r', 1));",
        "export const Quiet = (n: string) => applyDecorators(SetMetadata('q', n));",
        "export function Pushed(): ClassDecorator { const fns: Function[] = []; fns.push(() => console.log('x')); return () => fns.forEach((f) => f()); }",
        "export function Changed(): ClassDecorator { const o = { f: () => undefined as unknown }; o.f = () => console.log('z'); return () => { o.f(); }; }",
        "export function Setter(): ClassDecorator { return () => { const o = { set x(v: number) { console.log(v); } }; o.x = 1; }; }",
    ]);
    let handlers = lines(&[
        "import { applyDecorators } from '@nestjs/common';",
        "import { ByRef, Changed, Combo, decorators, Handler, Mark, Pushed, Quiet, Setter } from './registry';",
        "const H = Handler;",
        "const { handler: H2 } = decorators;",
        "const cond = Math.random() > 2;",
        "const H3 = cond ? Handler : Handler;",
        "const M = Mark;",
        "@H('a')",
        "export class A {}",
        "@decorators.handler('b')",
        "export class B {}",
        "@H2('c')",
        "export class C2 {}",
        "@H3('d')",
        "export class D {}",
        "@M()",
        "export class E {}",
        "@Combo('f')",
        "export class F {}",
        "@ByRef()",
        "export class G {}",
        "@applyDecorators(Handler('h'))",
        "export class H4 {}",
        "@Quiet('q')",
        "export class Q {}",
        "@Pushed()",
        "export class P {}",
        "@Changed()",
        "export class Ch {}",
        "@Setter()",
        "export class S {}",
    ]);
    let app = module(
        &[
            "import './handlers';",
            "import { registry } from './registry';",
        ],
        "{ n: registry.length }",
    );
    let what = "calls `registry.push()`";
    refused(
        "module-statements-decorator-aliases",
        &[
            ("src/app.module.ts", &app),
            ("src/registry.ts", &registry),
            ("src/handlers.ts", &handlers),
        ],
        &[
            decorator("@H()", "A", what, "src/handlers.ts:8:1"),
            decorator("@decorators.handler()", "B", what, "src/handlers.ts:10:1"),
            decorator("@H2()", "C2", what, "src/handlers.ts:12:1"),
            decorator("@H3()", "D", what, "src/handlers.ts:14:1"),
            decorator(
                "@M()",
                "E",
                "assigns `process.env.MODE`",
                "src/handlers.ts:16:1",
            ),
            decorator("@Combo()", "F", what, "src/handlers.ts:18:1"),
            decorator("@ByRef()", "G", what, "src/handlers.ts:20:1"),
            package_decorator("@applyDecorators()", "H4", what, "src/handlers.ts:22:1"),
            decorator(
                "@Pushed()",
                "P",
                "calls `console.log()`",
                "src/handlers.ts:26:1",
            ),
            decorator(
                "@Changed()",
                "Ch",
                "calls `o.f()` of the application",
                "src/handlers.ts:28:1",
            ),
            decorator("@Setter()", "S", "assigns `o.x`", "src/handlers.ts:30:1"),
        ],
    );
}

#[test]
fn top_level_using_is_refused() {
    // Node calls the value's `[Symbol.dispose]()` when the file has loaded.
    let res = lines(&[
        "export const x = 1;",
        "using res = { [Symbol.dispose]() { console.log('disposed'); } };",
    ]);
    let app = module(&["import { x } from './res';"], "{ x }");
    refused(
        "module-statements-using",
        &[("src/app.module.ts", &app), ("src/res.ts", &res)],
        &[(
            "NU0004",
            "the `using` declaration of `res` at the top level of a file is not supported yet: Node calls its value's `[Symbol.dispose]()` when the file has loaded, and the binary does not run the module-level statements of files other than the entry file yet".to_owned(),
            "src/res.ts:2:1",
        )],
    );
}

#[test]
fn forms_of_the_pure_grammar_check() {
    // Load-time code made only of the pure grammar: literals, templates, reads, operators,
    // literals of pure parts, functions and classes only defined, destructured pure
    // built-ins, callbacks that change only their own values, followed functions of the
    // application without effects (an enum member, a computed name, a mixin, a decorator
    // that mutates an object it was given fresh), decorators through aliases that only
    // return package decorators, a package decorator given an instance of the
    // application's class whose construction has no effect, a decorator applying the
    // package decorators an array it built holds, and one that throws only on a bad
    // argument (a `throw` stops the load in Node: a Known difference).
    let values = lines(&[
        "import { join } from 'node:path';",
        "export const list = [1, 2, 3];",
        "export const helpers = { n: 1, hello() { console.log('hi'); } };",
        "const { keys, entries } = Object;",
        "const k = keys({ a: 1 });",
        "const e = entries({ a: 1 }).map(([a, b]) => `${a}${b}`);",
        "const p = join('a', 'b');",
        "const t = typeof list === 'object' ? -list.length : ~1;",
        "const big = 2 ** 10 + (1 << 3) + (list.length > 1 ? 1 : 0);",
        "const spread = [...[1, 2], ...list];",
        "const o = { ...{ a: 1 }, b: list[0], [`k${1}`]: 2 };",
        "const cls = class { m() { return 1; } };",
        "const local = list.map((x) => { let y = x; y *= 2; y ||= 3; const box: { v?: number } = {}; box.v ??= y; return box; });",
        "const trimmed = (process.env.HOME ?? '').trim();",
        "const filtered = ['a', ''].filter(Boolean).map(String);",
    ]);
    let defs = lines(&[
        "import { applyDecorators, Injectable, SetMetadata, UseGuards, CanActivate } from '@nestjs/common';",
        "export function pure(n: number): number { const a = [n]; a.push(1); return a.length; }",
        "export const Tag = (name: string) => SetMetadata('tag', name);",
        "export const Both = (name: string) => applyDecorators(Tag(name), SetMetadata('both', true));",
        "const T = Tag;",
        "export const decos = { tag: Tag };",
        "export function mixin<B extends new (...a: any[]) => object>(Base: B) { return class extends Base { static readonly kind = 'm'; }; }",
        "class Base0 {}",
        "export class Mixed extends mixin(Base0) {}",
        "export enum E { A = 1 << 2, B = 'x'.length, C = pure(2) }",
        "export function Mut(o: { x?: number }) { o.x = 1; return SetMetadata('o', o); }",
        "export class Guard implements CanActivate { private readonly x = 1; constructor(private readonly name = 'g') {} canActivate() { return true; } }",
        "@T('a')",
        "@Both('b')",
        "@decos.tag('c')",
        "@Mut({})",
        "@UseGuards(new Guard())",
        "@Injectable()",
        "export class Svc {}",
        "export class Keys { [`k${pure(1)}`]() { return 1; } }",
        "function rules() { const list: ClassDecorator[] = []; list.push(SetMetadata('r', 1)); return list; }",
        "export function Ruled(n: number): ClassDecorator { if (n < 0) throw new Error('negative'); return (t) => { rules().forEach((rule) => rule(t)); }; }",
        "@Ruled(1)",
        "export class Rules {}",
    ]);
    let app = module(
        &["import { list } from './values';", "import './defs';"],
        "{ list }",
    );
    let (ok, stderr) = check_files(
        "module-statements-pure-grammar",
        &[
            ("src/app.module.ts", &app),
            ("src/values.ts", &values),
            ("src/defs.ts", &defs),
        ],
    );
    assert!(ok, "{stderr}");
}

/// An NU0004 for a decorator whose origin (the application's or a package's) the binary
/// cannot resolve, whose computation `what`.
fn unknown_decorator<'a>(
    text: &str,
    class: &str,
    what: &str,
    at: &'a str,
) -> (&'static str, String, &'a str) {
    (
        "NU0004",
        format!(
            "`{text}` is not supported yet: Node computes and applies this decorator when `{class}` is defined, which {what}, and the binary cannot tell where this decorator comes from (the application or a package), so it does not run it"
        ),
        at,
    )
}

#[test]
fn objects_lets_callbacks_options_and_namespaces_are_not_taken_as_pure() {
    // The third verification of the 0.15.0 candidate: `Object(x)` returns `x` when it is an
    // object; a write through a member of a local object changes what that member holds; a
    // reassigned `let` holds what it was given last; a callback typed `any` is called; a
    // built-in calls a callback it is given later; `readFileSync()` writes with a writing
    // flag and moves a file descriptor's position; a sticky expression's `lastIndex` moves;
    // and `namespace A.B {}` runs its statements.
    let leaks = lines(&[
        "import { shared } from './shared';",
        "import { randomBytes, randomInt } from 'node:crypto';",
        "import { readFileSync } from 'node:fs';",
        "export const x = 1;",
        "const list = [1, 2, 3];",
        "const sticky = /x/y;",
        "const r1 = Object.assign(Object(shared), { a: 5 });",
        "const r2 = Object.assign(new Object(shared), { a: 6 });",
        "const r3 = Object.assign(Object(process.env), { MODE: 'object' });",
        "const r4 = [1].map(() => { const o = { s: shared }; o.s.a = 7; return 1; });",
        "const r5 = [1].map(() => { const o = [list]; o[0][0] = 99; return 1; });",
        "const r6 = [1].map(() => { let o: { a: number } = { a: 0 }; o = shared; o.a = 8; return 1; });",
        "const f: any = () => console.log('x');",
        "const r7 = [1].forEach(f);",
        "function logIt() { console.log('y'); }",
        "const r8 = [1].forEach(logIt as any);",
        "const r9 = randomBytes(4, () => { console.log('rb'); });",
        "const r10 = randomInt(10, () => undefined);",
        "const r11 = readFileSync('victim.txt', { flag: 'w+' });",
        "const r12 = readFileSync('victim.txt', { flag: 'a+' });",
        "export namespace A.B { export const k = 1; console.log('dotted'); }",
        "export namespace P.Q.R { export const v = Object.assign(shared, { a: 9 }); }",
        "const r13 = [1].map(() => { const o = { e: process.env }; o.e.MODE = 'nested'; return 1; });",
        "const r14 = 'x'.replace(sticky, '');",
        "const r15 = readFileSync(3);",
    ]);
    let app = module(
        &["import { shared } from './shared';", "import './leaks';"],
        "shared",
    );
    let at = |line: u32, column: u32| format!("src/leaks.ts:{line}:{column}");
    let positions: Vec<String> = [
        (7, 12),
        (8, 12),
        (9, 12),
        (10, 53),
        (11, 46),
        (12, 73),
        (14, 24),
        (16, 24),
        (17, 27),
        (18, 27),
        (19, 42),
        (20, 42),
        (21, 44),
        (22, 43),
        (23, 59),
        (24, 25),
        (25, 26),
    ]
    .iter()
    .map(|&(l, c)| at(l, c))
    .collect();
    let p = |i: usize| positions[i].as_str();
    refused(
        "module-statements-repair-3",
        &[
            ("src/app.module.ts", &app),
            ("src/shared.ts", SHARED),
            ("src/leaks.ts", &leaks),
        ],
        &[
            unread("r1", "calls `Object.assign()`", p(0)),
            unread("r2", "calls `Object.assign()`", p(1)),
            unread("r3", "calls `Object.assign()`", p(2)),
            unread("r4", "assigns `o.s.a`", p(3)),
            unread("r5", "assigns `o[0][0]`", p(4)),
            unread("r6", "assigns `o.a`", p(5)),
            unread(
                "r7",
                "calls `f()` of the application (through `[1].forEach()`)",
                p(6),
            ),
            unread(
                "r8",
                "calls `logIt()` of the application (through `[1].forEach()`)",
                p(7),
            ),
            unread(
                "r9",
                "passes a function to `randomBytes()`, which Node may call",
                p(8),
            ),
            unread(
                "r10",
                "passes a function to `randomInt()`, which Node may call",
                p(9),
            ),
            unread(
                "r11",
                "calls `readFileSync()` with the flag `'w+'`, which can write the file",
                p(10),
            ),
            unread(
                "r12",
                "calls `readFileSync()` with the flag `'a+'`, which can write the file",
                p(11),
            ),
            statement("the call `console.log()`", p(12)),
            unread("v", "calls `Object.assign()`", p(13)),
            unread("r13", "assigns `o.e.MODE`", p(14)),
            unread(
                "r14",
                "calls `'x'.replace()` with a regular expression whose `lastIndex` it may move",
                p(15),
            ),
            unread(
                "r15",
                "calls `readFileSync()` with what may be a file descriptor, whose position it moves",
                p(16),
            ),
        ],
    );
}

#[test]
fn decorators_of_unknown_origin_are_not_called_a_package_s() {
    // A decorator held by a `Map`, an array or a `require()`d file of the application is
    // not a package's: the message says the binary cannot tell where it comes from. A
    // package decorator's argument whose constructor writes through `this.s` and an
    // application decorator writing through a local object's member are effects.
    let registry = lines(&[
        "export const registry: string[] = [];",
        "export function Handler(n: string): ClassDecorator { return () => { registry.push(n); }; }",
    ]);
    let decs = lines(&[
        "import { SetMetadata } from '@nestjs/common';",
        "import { registry } from './registry';",
        "import { shared } from './shared';",
        "const reg = require('./registry');",
        "const decs = new Map<string, ClassDecorator>([['c', () => { registry.push('m'); }]]);",
        "const arr: ClassDecorator[] = [() => { registry.push('a'); }];",
        "@(decs.get('c')!)",
        "export class K1 {}",
        "@(arr.at(0)!)",
        "export class K2 {}",
        "@reg.Handler('c')",
        "export class K3 {}",
        "class Cfg { s = shared; constructor() { this.s.a = 12; } }",
        "@SetMetadata('k', new Cfg())",
        "export class K4 {}",
        "function Tag(): ClassDecorator { const o = { s: shared }; o.s.a = 11; return () => undefined; }",
        "@Tag()",
        "export class K5 {}",
    ]);
    let app = module(
        &[
            "import './decs';",
            "import { registry } from './registry';",
            "import { shared } from './shared';",
        ],
        "{ n: registry.length, shared }",
    );
    refused(
        "module-statements-decorator-origin",
        &[
            ("src/app.module.ts", &app),
            ("src/shared.ts", SHARED),
            ("src/registry.ts", &registry),
            ("src/decs.ts", &decs),
        ],
        &[
            unknown_decorator(
                "@(decs.get('c')!)",
                "K1",
                "calls `decs.get('c')()` (the binary cannot tell that this has no effect)",
                "src/decs.ts:7:1",
            ),
            unknown_decorator(
                "@(arr.at(0)!)",
                "K2",
                "calls `arr.at(0)()` (the binary cannot tell that this has no effect)",
                "src/decs.ts:9:1",
            ),
            unknown_decorator(
                "@reg.Handler('c')",
                "K3",
                "calls `reg.Handler()` (the binary cannot tell that this has no effect)",
                "src/decs.ts:11:1",
            ),
            package_decorator(
                "@SetMetadata()",
                "K4",
                "assigns `this.s.a`",
                "src/decs.ts:14:1",
            ),
            decorator("@Tag()", "K5", "assigns `o.s.a`", "src/decs.ts:17:1"),
            unread(
                "reg",
                "calls `require()` (it loads a module and runs its code)",
                "src/decs.ts:4:13",
            ),
        ],
    );
}

#[test]
fn fresh_members_read_flags_and_kept_callbacks_check() {
    // The controls of the test above: `Object()` of nothing or a primitive, a write through
    // a member that is itself a value the computation made, a `let` assigned only once, a
    // typed array of a length, `readFileSync()` with an encoding or the read flag,
    // `randomBytes()` without a callback, a global expression (its `lastIndex` ends at 0),
    // a function `util.promisify()` only keeps, and a `replace()` callback without effects.
    let values = lines(&[
        "import { readFileSync } from 'node:fs';",
        "import { randomBytes } from 'node:crypto';",
        "import { promisify } from 'node:util';",
        "export const list = [1, 2, 3];",
        "const PLAIN = /x/g;",
        "const c1 = Object.assign(Object(), { a: 1 });",
        "const c2 = Object.assign(Object('s'), { a: 1 });",
        "const c3 = [1].map(() => { const o = { s: { a: 1 } }; o.s.a = 2; return o; });",
        "const c4 = [1].map(() => { const o = [[1]]; o[0][0] = 2; const p = [o[0]]; p[0][0] = 3; return o; });",
        "const c5 = [1].map((n) => { let o = { a: n }; o.a = 2; return o; });",
        "const c6 = [1].map(() => { const v = new Uint8Array(4); v[0] = 1; return v; });",
        "const c7 = readFileSync('package.json', 'utf8');",
        "const c8 = readFileSync('package.json', { encoding: 'utf8', flag: 'r' });",
        "const c9 = randomBytes(4);",
        "const c10 = 'xx'.replace(PLAIN, '').replace(/x/g, '');",
        "const c11 = list.map(String).filter(Boolean);",
        "const c12 = promisify(setTimeout);",
        "const c13 = 'a-b'.replace(/-/g, (m) => m.toUpperCase());",
    ]);
    let app = module(&["import { list } from './values';"], "{ list }");
    let (ok, stderr) = check_files(
        "module-statements-repair-3-pure",
        &[("src/app.module.ts", &app), ("src/values.ts", &values)],
    );
    assert!(ok, "{stderr}");
}

/// An NU0004 for the application's decorator `text` whose returned value Node puts in place
/// of what it decorates (`target`: `the class `X`` or `the method `m` of `X``, with the
/// result `kind` names), `value` the returned expression or what it is.
fn decorator_result<'a>(
    text: &str,
    target: &str,
    value: &str,
    at: &'a str,
) -> (&'static str, String, &'a str) {
    let what = if target.starts_with("the class") {
        format!("Node replaces {target} with the value this decorator can return ({value})")
    } else {
        format!(
            "Node defines {target} with the property descriptor this decorator can return ({value})"
        )
    };
    (
        "NU0004",
        format!(
            "`{text}` is not supported yet: {what}, and the binary does not run the application's decorators"
        ),
        at,
    )
}

#[test]
fn decorators_whose_result_replaces_what_they_decorate_are_refused() {
    // TypeScript's `__decorate` puts what a class decorator returns in place of the class
    // and defines a member with the property descriptor its decorator returns; the binary
    // does not run the application's decorators, so on a class that is neither a provider
    // nor created with `new` such a decorator would pass and the binary answer differently.
    // `applyDecorators()` hands such a result on (@nestjs/common 12.6.1 on, installed here).
    let decs = lines(&[
        "import { SetMetadata, applyDecorators } from '@nestjs/common';",
        "export function Wrap(): MethodDecorator { return (t: any, k: any, d: any) => ({ ...d, value: () => 'wrapped' }); }",
        "export function Swap<T extends new (...a: any[]) => any>(C: T) { return class extends C { static greet() { return 'swapped'; } }; }",
        "export function Prop(): PropertyDecorator { return (() => ({ value: 'decorated', writable: true })) as any; }",
        "export class Decs { static keep(t: any, k: any, d: any) { return d; } }",
        "export function Maybe(on: boolean): MethodDecorator { return (t: any, k: any, d: any) => { if (on) return { ...d, value: () => 'maybe' }; return undefined; }; }",
        "export function Later(): ClassDecorator { return (async () => {}) as any; }",
        "function make() { return () => (t: any) => class extends t {}; }",
        "export const Made: any = (t: any) => make()()(t);",
        "export const Both = () => applyDecorators(SetMetadata('b', 1), Wrap());",
    ]);
    let helpers = lines(&[
        "import { Both, Decs, Later, Made, Maybe, Prop, Swap, Wrap } from './decs';",
        "@Swap",
        "export class Util {",
        "  @Wrap()",
        "  static greet() { return 'plain'; }",
        "  @Prop()",
        "  static word = 'plain';",
        "  @Decs.keep",
        "  static keep() { return 1; }",
        "  @Maybe(true)",
        "  static maybe() { return 2; }",
        "}",
        "@Later()",
        "export class Late {}",
        "@Made",
        "export class Twice {}",
        "export class Composed {",
        "  @Both()",
        "  static both() { return 3; }",
        "}",
    ]);
    let app = module(&["import './helpers';"], "1");
    refused(
        "module-statements-decorator-results",
        &[
            ("src/app.module.ts", &app),
            ("src/decs.ts", &decs),
            ("src/helpers.ts", &helpers),
        ],
        &[
            decorator_result(
                "@Swap",
                "the class `Util`",
                "`class extends C { static greet() { return 'swapped'; } }`",
                "src/helpers.ts:2:1",
            ),
            decorator_result(
                "@Wrap()",
                "the method `greet` of `Util`",
                "`({ ...d, value: () => 'wrapped' })`",
                "src/helpers.ts:4:3",
            ),
            decorator_result(
                "@Prop()",
                "the property `word` of `Util`",
                "`({ value: 'decorated', writable: true })`",
                "src/helpers.ts:6:3",
            ),
            decorator_result(
                "@Decs.keep",
                "the method `keep` of `Util`",
                "`d`",
                "src/helpers.ts:8:3",
            ),
            decorator_result(
                "@Maybe()",
                "the method `maybe` of `Util`",
                "`{ ...d, value: () => 'maybe' }`",
                "src/helpers.ts:10:3",
            ),
            decorator_result(
                "@Later()",
                "the class `Late`",
                "a promise",
                "src/helpers.ts:13:1",
            ),
            decorator_result(
                "@Made",
                "the class `Twice`",
                "`make()()(t)`",
                "src/helpers.ts:15:1",
            ),
            decorator_result(
                "@Both()",
                "the method `both` of `Composed`",
                "`({ ...d, value: () => 'wrapped' })`, from a decorator that `applyDecorators()` applies, which returns their results from @nestjs/common 12.6.1 on",
                "src/helpers.ts:18:3",
            ),
        ],
    );
}

#[test]
fn destructuring_defaults_of_unread_values_are_refused() {
    // Node runs a binding pattern's defaults (when the member is `undefined`) and computed
    // keys while it destructures a module-level value; the binary computes only the values
    // translated code reads.
    let values = lines(&[
        "import { shared } from './shared';",
        "function make() { console.log('default made'); return 1; }",
        "const { z = make() } = shared as any;",
        "const { y = (process.env.MODE = 'pattern') } = {} as any;",
        "const [first = console.log('array default')] = [] as any[];",
        "const { n: { m = (shared.a = 9) } } = { n: {} } as any;",
        "const { [make()]: k } = shared as any;",
    ]);
    let app = module(&["import './values';"], "1");
    let default = |name: &str, value: &str, what: &str, at: &'static str| {
        (
            "NU0004",
            format!(
                "`{name}` is not supported yet: Node destructures it when its file loads, running the default `{value}` of its pattern when that member is `undefined`, which {what}, and the binary computes only the module-level values that translated code reads, which `{name}` is not"
            ),
            at,
        )
    };
    refused(
        "module-statements-pattern-defaults",
        &[
            ("src/app.module.ts", &app),
            ("src/shared.ts", SHARED),
            ("src/values.ts", &values),
        ],
        &[
            default("{ z = make() }", "make()", "calls `make()` of the application", "src/values.ts:3:13"),
            default(
                "{ y = (process.env.MODE = 'pattern') }",
                "(process.env.MODE = 'pattern')",
                "assigns `process.env.MODE`",
                "src/values.ts:4:14",
            ),
            default(
                "[first = console.log('array default')]",
                "console.log('array default')",
                "calls `console.log()`",
                "src/values.ts:5:16",
            ),
            default(
                "{ n: { m = (shared.a = 9) } }",
                "(shared.a = 9)",
                "assigns `shared.a`",
                "src/values.ts:6:19",
            ),
            (
                "NU0004",
                "`{ [make()]: k }` is not supported yet: Node destructures it when its file loads, computing the key `[make()]` of its pattern, which calls `make()` of the application, and the binary computes only the module-level values that translated code reads, which `{ [make()]: k }` is not".to_string(),
                "src/values.ts:7:10",
            ),
        ],
    );
}

#[test]
fn decorator_results_and_pattern_defaults_that_change_nothing_pass() {
    // The controls of the two tests above: a parameter decorator's result (TypeScript's
    // `__param` drops it), decorators that return `undefined`, a package's `void` function's
    // result, a property decorator `applyDecorators()` applies (it drops a property's),
    // decorators made by a package (`SetMetadata()` through a function that hands it on,
    // `Reflector.createDecorator()`), and pattern defaults without effects.
    let decs = lines(&[
        "import 'reflect-metadata';",
        "import { SetMetadata, applyDecorators } from '@nestjs/common';",
        "import { Reflector } from '@nestjs/core';",
        "export function Par(): ParameterDecorator { return (() => 'x') as any; }",
        "export function Nop(): MethodDecorator { return () => undefined; }",
        "export function Nop2(): MethodDecorator { return (t: any) => { if (t) return; }; }",
        "export function Nop3(): MethodDecorator { return (t: any) => void t; }",
        "export function Mark(): ClassDecorator { return (t) => Reflect.defineMetadata('m', 1, t); }",
        "export function Prop(): PropertyDecorator { return (() => ({ value: 'decorated' })) as any; }",
        "export const Both = () => applyDecorators(Prop(), SetMetadata('b', 1));",
        "function pick<T>(d: T) { return d; }",
        "export const Tag = () => pick(SetMetadata('k', 1));",
        "export const Roles = Reflector.createDecorator<string[]>();",
    ]);
    let helpers = lines(&[
        "import { Both, Mark, Nop, Nop2, Nop3, Par, Roles, Tag } from './decs';",
        "import { shared } from './shared';",
        "const { q = 2, w: [e = 'x'] = [] } = shared as any;",
        "@Mark()",
        "@Tag()",
        "@Roles(['a'])",
        "export class Util {",
        "  @Nop() @Nop2() @Nop3()",
        "  static greet(@Par() n?: number) { return n; }",
        "  @Both()",
        "  static both = 1;",
        "}",
    ]);
    let app = module(&["import './helpers';"], "1");
    let (ok, stderr) = check_files(
        "module-statements-decorator-results-pass",
        &[
            ("src/app.module.ts", &app),
            ("src/shared.ts", SHARED),
            ("src/decs.ts", &decs),
            ("src/helpers.ts", &helpers),
        ],
    );
    assert!(ok, "{stderr}");
}

#[test]
fn apply_decorators_held_in_the_application_s_values_is_followed() {
    // `applyDecorators` reached through a `const`, a destructuring of the package's
    // namespace, a conditional or an object literal's property is the package's function:
    // the decorators it applies are checked like those of a direct call, for their effects
    // and (@nestjs/common 12.6.1 on, installed here) for the results it hands on.
    let decs = lines(&[
        "import * as common from '@nestjs/common';",
        "import { applyDecorators, SetMetadata } from '@nestjs/common';",
        "export function Wrap(): MethodDecorator { return (t: any, k: any, d: any) => ({ ...d, value: () => 'wrapped' }); }",
        "export function Swap<T extends new (...a: any[]) => any>(C: T) { return class extends C { static greet() { return 'swapped'; } }; }",
        "export function Log(): MethodDecorator { return () => { console.log('decorated'); }; }",
        "const compose = applyDecorators;",
        "const { applyDecorators: ad } = common;",
        "const on: boolean = true;",
        "const pick = on ? applyDecorators : applyDecorators;",
        "const tools = { compose: applyDecorators };",
        "export const ByConst = () => compose(Wrap());",
        "export const ByPattern = () => ad(SetMetadata('k', 1), Swap as ClassDecorator);",
        "export const ByTernary = () => pick(Wrap());",
        "export const ByMember = () => tools.compose(Wrap());",
        "export const Logged = () => ad(Log());",
    ]);
    let helpers = lines(&[
        "import { ByConst, ByMember, ByPattern, ByTernary, Logged } from './decs';",
        "export class Util {",
        "  @ByConst()",
        "  static a() { return 1; }",
        "  @ByTernary()",
        "  static b() { return 2; }",
        "  @ByMember()",
        "  static c() { return 3; }",
        "}",
        "@ByPattern()",
        "export class Swapped {}",
        "export class Logs {",
        "  @Logged()",
        "  static d() { return 4; }",
        "}",
    ]);
    let app = module(&["import './helpers';"], "1");
    let wrapped = "`({ ...d, value: () => 'wrapped' })`, from a decorator that `applyDecorators()` applies, which returns their results from @nestjs/common 12.6.1 on";
    refused(
        "module-statements-apply-decorators-aliases",
        &[
            ("src/app.module.ts", &app),
            ("src/decs.ts", &decs),
            ("src/helpers.ts", &helpers),
        ],
        &[
            decorator_result(
                "@ByConst()",
                "the method `a` of `Util`",
                wrapped,
                "src/helpers.ts:3:3",
            ),
            decorator_result(
                "@ByTernary()",
                "the method `b` of `Util`",
                wrapped,
                "src/helpers.ts:5:3",
            ),
            decorator_result(
                "@ByMember()",
                "the method `c` of `Util`",
                wrapped,
                "src/helpers.ts:7:3",
            ),
            decorator_result(
                "@ByPattern()",
                "the class `Swapped`",
                "`class extends C { static greet() { return 'swapped'; } }`, from a decorator that `applyDecorators()` applies, which returns their results from @nestjs/common 12.6.1 on",
                "src/helpers.ts:10:1",
            ),
            decorator(
                "@Logged()",
                "Logs",
                "calls `console.log()`",
                "src/helpers.ts:13:3",
            ),
        ],
    );
}

#[test]
fn decorator_results_that_may_be_a_value_stay_refused() {
    // A call's result counts as ignored only when it cannot be a value: a function typed
    // to return `void` may return one, and so may the application's function the binary
    // follows; `false` is not `undefined` or `null` (reflect-metadata throws on it).
    let decs = lines(&[
        "const swap: (C: any) => void = (C: any) => class extends C {};",
        "export function Lie(): ClassDecorator { return ((C: any) => swap(C)) as any; }",
        "function same(C: any) { return C; }",
        "export function Same(): ClassDecorator { return ((C: any) => same(C)) as any; }",
        "function pick(C: any, on: boolean) { if (on) return null; return class extends C {}; }",
        "export function Pick(): ClassDecorator { return ((C: any) => pick(C, false)) as any; }",
        "export function F(): any { return (t: any, k: any, d: any) => false; }",
    ]);
    let helpers = lines(&[
        "import { F, Lie, Pick, Same } from './decs';",
        "@Lie()",
        "export class A {}",
        "@Same()",
        "export class B {}",
        "@Pick()",
        "export class C {",
        "  @F()",
        "  static f() { return 1; }",
        "}",
    ]);
    let app = module(&["import './helpers';"], "1");
    refused(
        "module-statements-decorator-results-values",
        &[
            ("src/app.module.ts", &app),
            ("src/decs.ts", &decs),
            ("src/helpers.ts", &helpers),
        ],
        &[
            decorator_result("@Lie()", "the class `A`", "`swap(C)`", "src/helpers.ts:2:1"),
            decorator_result(
                "@Same()",
                "the class `B`",
                "`same(C)`",
                "src/helpers.ts:4:1",
            ),
            decorator_result(
                "@Pick()",
                "the class `C`",
                "`pick(C, false)`",
                "src/helpers.ts:6:1",
            ),
            decorator_result(
                "@F()",
                "the method `f` of `C`",
                "`false`",
                "src/helpers.ts:8:3",
            ),
        ],
    );
}

#[test]
fn apply_decorators_aliases_and_ignored_decorator_results_pass() {
    // The controls of the two tests above: aliases of `applyDecorators` that apply only
    // metadata, and decorators whose result reflect-metadata's `Reflect.decorate` ignores
    // (`undefined` and `null`): `null`, a value typed only `null` or `undefined`, and a call
    // of the application's function that returns nothing or only such values.
    let decs = lines(&[
        "import 'reflect-metadata';",
        "import * as common from '@nestjs/common';",
        "import { applyDecorators, SetMetadata } from '@nestjs/common';",
        "const compose = applyDecorators;",
        "const { applyDecorators: ad } = common;",
        "export function Mark(): MethodDecorator { return (t: any, k: any) => { Reflect.defineMetadata('m', 1, t, k); }; }",
        "export function Nul(): any { return (t: any, k: any, d: any) => null; }",
        "export function ClassNul(): any { return (C: any) => null; }",
        "function mark(t: any): void { Reflect.defineMetadata('m', 1, t); }",
        "export function Marked(): ClassDecorator { return (t) => mark(t); }",
        "function nothing(t: any): object | null { if (t) Reflect.defineMetadata('n', 1, t); return null; }",
        "export function Nothing(): ClassDecorator { return ((C: any) => nothing(C)) as any; }",
        "export function Either(on: boolean): MethodDecorator { return (t: any, k: any, d: any) => (on ? null : undefined) as any; }",
        "const tools = { mark(t: any, k: any): void { Reflect.defineMetadata('m', 1, t, k); } };",
        "export function ToolMark(): MethodDecorator { return (t, k) => tools.mark(t, k); }",
        "export const Quiet = () => compose(SetMetadata('a', 1), Mark());",
        "export const Quiet2 = () => ad(SetMetadata('b', 1), Nul());",
    ]);
    let helpers = lines(&[
        "import { ClassNul, Either, Marked, Nothing, Nul, Quiet, Quiet2, ToolMark } from './decs';",
        "@ClassNul()",
        "@Marked()",
        "@Nothing()",
        "export class Util {",
        "  @Nul() @Either(true) @ToolMark()",
        "  static a() { return 1; }",
        "  @Quiet() @Quiet2()",
        "  static b() { return 2; }",
        "}",
    ]);
    let app = module(&["import './helpers';"], "1");
    let (ok, stderr) = check_files(
        "module-statements-ignored-decorator-results-pass",
        &[
            ("src/app.module.ts", &app),
            ("src/decs.ts", &decs),
            ("src/helpers.ts", &helpers),
        ],
    );
    assert!(ok, "{stderr}");
}
