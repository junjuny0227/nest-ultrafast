//! Top-level code of the files Node loads other than the entry file (frontend/lib/handler.mjs
//! `checkModuleStatements`): a statement the binary would not run, and a module-level value
//! nothing translated reads whose computation has an effect or waits, are located NU0004s,
//! since Node runs them when the file loads and the binary computes only the module-level
//! values that translated code reads.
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
