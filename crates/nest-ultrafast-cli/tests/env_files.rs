//! dotenv and its relatives outside `ConfigModule.forRoot()` (frontend/lib/handler.mjs
//! `checkEnvFileLoads`): every load of env files in a file Node loads is a located NU0006,
//! since the binary does not run them and `process.env` would differ from Node's.
//!
//! These need Node.js and `npm install` at the repository root (for TypeScript, the
//! `@nestjs/*` type declarations, @nestjs/config, dotenv and dotenv-expand).

use std::{
    path::{Path, PathBuf},
    process::Command,
};

const TSCONFIG: &str = include_str!("fixtures/unsupported-create-options/tsconfig.json");
const MAIN: &str = "import { NestFactory } from '@nestjs/core';\nimport { AppModule } from './app.module';\n\nasync function bootstrap() {\n  const app = await NestFactory.create(AppModule);\n  await app.listen(3000);\n}\nvoid bootstrap();\n";
const TAIL: &str = "env files are loaded by `ConfigModule.forRoot()` of @nestjs/config, before any code of the application";

/// The text of `lines`, one per line (so a line number is an index plus one).
fn lines(lines: &[&str]) -> String {
    lines.iter().map(|line| format!("{line}\n")).collect()
}

/// An `app.module.ts` that loads `head` first and then a controller with a service.
fn module(head: &[&str], service: &str) -> String {
    format!(
        "{}import {{ Controller, Get, Injectable, Module }} from '@nestjs/common';\n\n{service}\n@Controller()\nexport class C {{\n  constructor(private readonly s: S) {{}}\n\n  @Get()\n  get() {{\n    return this.s.get();\n  }}\n}}\n\n@Module({{ controllers: [C], providers: [S] }})\nexport class AppModule {{}}\n",
        lines(head)
    )
}

const SERVICE: &str = "@Injectable()\nexport class S {\n  get() {\n    return 'x';\n  }\n}\n";

/// `nest-ultrafast check` of an app with these files (besides `tsconfig.json` and a
/// default `src/main.ts`): success and stderr.
fn check_files(name: &str, files: &[(&str, &str)]) -> (bool, String) {
    let app = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&app);
    let base = [("tsconfig.json", TSCONFIG), ("src/main.ts", MAIN)];
    for (path, text) in base.iter().chain(files) {
        let path = app.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    check_dir(&app)
}

/// `nest-ultrafast check` of the app in `app`: success and stderr.
fn check_dir(app: &Path) -> (bool, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_nest-ultrafast"))
        .args(["check", "--app", app.to_str().unwrap()])
        .output()
        .expect("run nest-ultrafast");
    (
        output.status.success(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

/// Exactly these diagnostics, each an NU0006 whose message starts with the first text,
/// ends with [`TAIL`], and is at the second (`src/<file>:line:column`).
fn refused(name: &str, files: &[(&str, &str)], expected: &[(&str, &str)]) {
    let (ok, stderr) = check_files(name, files);
    assert_refused(name, ok, &stderr, expected);
}

/// [`refused`] of a check's result.
fn assert_refused(name: &str, ok: bool, stderr: &str, expected: &[(&str, &str)]) {
    assert!(!ok, "{name} was accepted:\n{stderr}");
    for (message, at) in expected {
        let found = stderr.lines().enumerate().any(|(i, line)| {
            line.starts_with(&format!("error[NU0006]: {message}"))
                && line.ends_with(TAIL)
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

const LOADS: &str = "it loads env files into `process.env`, and the binary does not run dotenv; ";
const LOADS_WHEN: &str =
    "it loads env files into `process.env` when its file loads, and the binary does not run";

#[test]
fn config_module_and_forms_that_load_nothing_check() {
    // `ConfigModule.forRoot()` (which runs dotenv inside the package), a type, dotenv
    // loaded without a loader called, `parse()` of a string, and a loader in a file Node
    // never loads (no import reaches it).
    let module = module(
        &[
            "import 'dotenv';",
            "import type { DotenvConfigOutput } from 'dotenv';",
            "import { parse } from 'dotenv';",
            "import { ConfigModule } from '@nestjs/config';",
            "",
            "export type Output = DotenvConfigOutput;",
            "const parsed = parse('A=1');",
            "void parsed;",
            "@Module({ imports: [ConfigModule.forRoot({ isGlobal: true })] })",
            "export class EnvModule {}",
        ],
        SERVICE,
    )
    .replace(
        "@Module({ controllers",
        "@Module({ imports: [EnvModule], controllers",
    );
    let (ok, stderr) = check_files(
        "env-files-supported",
        &[
            ("src/app.module.ts", &module),
            (
                "src/cli.ts",
                "import * as dotenv from 'dotenv';\n\ndotenv.config();\n",
            ),
        ],
    );
    assert!(ok, "{stderr}");
    assert!(stderr.contains("packages: @nestjs/config)"), "{stderr}");
}

#[test]
fn loads_at_the_top_level_of_any_file_are_refused() {
    let module = module(
        &[
            "import './env/side';",
            "import './env/namespace';",
            "import './env/named';",
            "import './env/required';",
            "import { load } from './env/reexport';",
            "",
            "load();",
        ],
        SERVICE,
    );
    refused(
        "env-files-top-level",
        &[
            ("src/app.module.ts", &module),
            (
                "src/env/side.ts",
                &lines(&["import 'dotenv/config';", "import 'dotenv/config.js';"]),
            ),
            (
                "src/env/namespace.ts",
                &lines(&[
                    "import * as dotenv from 'dotenv';",
                    "",
                    "dotenv.config();",
                    "dotenv.configDotenv({ quiet: true });",
                    "dotenv.populate(process.env as Record<string, string>, { A: '1' });",
                    "export const loader = dotenv.config;",
                    "export const all = dotenv;",
                ]),
            ),
            (
                "src/env/named.ts",
                &lines(&[
                    "import dotenv, { config, config as loadEnv } from 'dotenv';",
                    "",
                    "config();",
                    "loadEnv({ path: '.env.local' });",
                    "dotenv.config({ quiet: true });",
                ]),
            ),
            (
                "src/env/required.ts",
                &lines(&[
                    "import dotenv = require('dotenv');",
                    "",
                    "require('dotenv/config');",
                    "require('dotenv').config();",
                    "dotenv.config();",
                ]),
            ),
            (
                "src/env/reexport.ts",
                "export { config as load } from 'dotenv';\n",
            ),
        ],
        &[
            (
                &format!("`import 'dotenv/config'` is not supported yet: {LOADS_WHEN} dotenv; "),
                "src/env/side.ts:1:1",
            ),
            (
                &format!("`import 'dotenv/config.js'` is not supported yet: {LOADS_WHEN} dotenv; "),
                "src/env/side.ts:2:1",
            ),
            (
                &format!("`dotenv.config()` is not supported yet: {LOADS}"),
                "src/env/namespace.ts:3:1",
            ),
            (
                &format!("`dotenv.configDotenv()` is not supported yet: {LOADS}"),
                "src/env/namespace.ts:4:1",
            ),
            (
                "`dotenv.populate()` is not supported yet: it writes values into `process.env`, and the binary does not run dotenv; ",
                "src/env/namespace.ts:5:1",
            ),
            (
                &format!("`dotenv.config` is not supported yet: {LOADS}"),
                "src/env/namespace.ts:6:23",
            ),
            (
                "`dotenv` (the module dotenv) as a value is not supported yet: nest-ultrafast cannot tell whether it loads env files into `process.env` through it, and the binary does not run dotenv; ",
                "src/env/namespace.ts:7:20",
            ),
            (
                &format!("`config()` is not supported yet: {LOADS}"),
                "src/env/named.ts:3:1",
            ),
            (
                &format!("`loadEnv()` (`config()` of dotenv) is not supported yet: {LOADS}"),
                "src/env/named.ts:4:1",
            ),
            (
                &format!("`dotenv.config()` is not supported yet: {LOADS}"),
                "src/env/named.ts:5:1",
            ),
            (
                &format!("`require('dotenv/config')` is not supported yet: {LOADS}"),
                "src/env/required.ts:3:1",
            ),
            (
                "`require('dotenv')` is not supported yet: what it returns is untyped, so nest-ultrafast cannot tell whether it loads env files into `process.env`, and the binary does not run dotenv; ",
                "src/env/required.ts:4:1",
            ),
            (
                &format!("`dotenv.config()` is not supported yet: {LOADS}"),
                "src/env/required.ts:5:1",
            ),
            (
                &format!("`load()` (`config()` of dotenv) is not supported yet: {LOADS}"),
                "src/app.module.ts:7:1",
            ),
        ],
    );
}

#[test]
fn loads_inside_functions_and_classes_are_refused_once() {
    // The constructor and the route's method are compiled (and refused there too); each
    // load is reported once. A function nothing calls is refused as well.
    let service = lines(&[
        "@Injectable()",
        "export class S {",
        "  private readonly env = dotenv.config();",
        "",
        "  constructor() {",
        "    dotenv.config();",
        "  }",
        "",
        "  get() {",
        "    configDotenv();",
        "    return 'x';",
        "  }",
        "}",
        "",
        "export function unused() {",
        "  dotenv.config();",
        "}",
    ]);
    refused(
        "env-files-functions",
        &[(
            "src/app.module.ts",
            &module(
                &[
                    "import * as dotenv from 'dotenv';",
                    "import { configDotenv } from 'dotenv';",
                ],
                &service,
            ),
        )],
        &[
            (
                &format!("`dotenv.config()` is not supported yet: {LOADS}"),
                "src/app.module.ts:7:26",
            ),
            (
                &format!("`dotenv.config()` is not supported yet: {LOADS}"),
                "src/app.module.ts:10:5",
            ),
            (
                &format!("`configDotenv()` is not supported yet: {LOADS}"),
                "src/app.module.ts:14:5",
            ),
            (
                &format!("`dotenv.config()` is not supported yet: {LOADS}"),
                "src/app.module.ts:20:3",
            ),
        ],
    );
}

#[test]
fn loads_in_the_entry_file_are_refused() {
    let main = lines(&[
        "import 'dotenv/config';",
        "import * as dotenv from 'dotenv';",
        "import { NestFactory } from '@nestjs/core';",
        "import { AppModule } from './app.module';",
        "",
        "async function bootstrap() {",
        "  dotenv.config({ override: true });",
        "  const app = await NestFactory.create(AppModule);",
        "  await app.listen(3000);",
        "}",
        "void bootstrap();",
    ]);
    refused(
        "env-files-entry",
        &[
            ("src/main.ts", &main),
            ("src/app.module.ts", &module(&[], SERVICE)),
        ],
        &[
            (
                &format!("`import 'dotenv/config'` is not supported yet: {LOADS_WHEN} dotenv; "),
                "src/main.ts:1:1",
            ),
            (
                &format!("`dotenv.config()` is not supported yet: {LOADS}"),
                "src/main.ts:7:3",
            ),
        ],
    );
}

#[test]
fn the_relatives_of_dotenv_are_refused() {
    // dotenv-expand is the repository's (a dependency of @nestjs/config); dotenv-flow and
    // @dotenvx/dotenvx are declarations only (the check reads declarations, not code).
    let module = module(
        &[
            "import 'dotenv-expand/config';",
            "import 'dotenv-flow/config';",
            "import '@dotenvx/dotenvx/config';",
            "import { expand } from 'dotenv-expand';",
            "import * as flow from 'dotenv-flow';",
            "import { config as dotenvx } from '@dotenvx/dotenvx';",
            "",
            "expand({ parsed: { A: '1' } });",
            "flow.config();",
            "flow.unload(['.env']);",
            "dotenvx();",
            "require('@dotenvx/dotenvx').set('A', '1');",
            "const parsed = flow.parse('A=1');",
            "void parsed;",
        ],
        SERVICE,
    );
    let declarations = "export declare function config(options?: object): object;\nexport declare function load(paths: string[]): object;\nexport declare function unload(paths: string[]): void;\nexport declare function set(key: string, value: string): object;\nexport declare function parse(text: string): Record<string, string>;\n";
    let relative = "it loads env files into `process.env`, and the binary does not run";
    refused(
        "env-files-relatives",
        &[
            ("src/app.module.ts", &module),
            (
                "node_modules/dotenv-flow/package.json",
                "{ \"name\": \"dotenv-flow\", \"version\": \"4.1.0\", \"types\": \"index.d.ts\" }\n",
            ),
            ("node_modules/dotenv-flow/index.d.ts", declarations),
            ("node_modules/dotenv-flow/config.d.ts", "export {};\n"),
            (
                "node_modules/@dotenvx/dotenvx/package.json",
                "{ \"name\": \"@dotenvx/dotenvx\", \"version\": \"2.38.2\", \"types\": \"index.d.ts\" }\n",
            ),
            ("node_modules/@dotenvx/dotenvx/index.d.ts", declarations),
            ("node_modules/@dotenvx/dotenvx/config.d.ts", "export {};\n"),
        ],
        &[
            (
                &format!(
                    "`import 'dotenv-expand/config'` is not supported yet: {LOADS_WHEN} dotenv-expand; "
                ),
                "src/app.module.ts:1:1",
            ),
            (
                &format!(
                    "`import 'dotenv-flow/config'` is not supported yet: {LOADS_WHEN} dotenv-flow; "
                ),
                "src/app.module.ts:2:1",
            ),
            (
                &format!(
                    "`import '@dotenvx/dotenvx/config'` is not supported yet: {LOADS_WHEN} @dotenvx/dotenvx; "
                ),
                "src/app.module.ts:3:1",
            ),
            (
                "`expand()` is not supported yet: it writes values into `process.env`, and the binary does not run dotenv-expand; ",
                "src/app.module.ts:8:1",
            ),
            (
                &format!("`flow.config()` is not supported yet: {relative} dotenv-flow; "),
                "src/app.module.ts:9:1",
            ),
            (
                "`flow.unload()` is not supported yet: it deletes values from `process.env`, and the binary does not run dotenv-flow; ",
                "src/app.module.ts:10:1",
            ),
            (
                &format!(
                    "`dotenvx()` (`config()` of @dotenvx/dotenvx) is not supported yet: {relative} @dotenvx/dotenvx; "
                ),
                "src/app.module.ts:11:1",
            ),
            (
                "`require('@dotenvx/dotenvx')` is not supported yet: what it returns is untyped",
                "src/app.module.ts:12:1",
            ),
        ],
    );
}

#[test]
fn loads_in_a_file_typeorm_loads_through_the_migrations_glob_are_refused() {
    // difftest/apps/orm-typeorm-migrate, whose `migrations` glob matches a file no import
    // reaches: TypeORM loads it in Node when the data source initializes.
    let from =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../difftest/apps/orm-typeorm-migrate");
    let app = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("env-files-migrations");
    let _ = std::fs::remove_dir_all(&app);
    for file in [
        "nest-cli.json",
        "package.json",
        "tsconfig.json",
        "tsconfig.build.json",
        "src/app.module.ts",
        "src/config/database.ts",
        "src/init.migration.ts",
        "src/item.entity.ts",
        "src/items.controller.ts",
        "src/main.ts",
        "src/migrations/1700000000001-AddPrice.ts",
        "src/migrations/1700000000002-ItemIndex.ts",
    ] {
        std::fs::create_dir_all(app.join(file).parent().unwrap()).unwrap();
        std::fs::copy(from.join(file), app.join(file)).unwrap();
    }
    let (ok, stderr) = check_dir(&app);
    assert!(ok, "{stderr}");
    let migration = app.join("src/migrations/1700000000002-ItemIndex.ts");
    let text = std::fs::read_to_string(&migration).unwrap();
    std::fs::write(
        &migration,
        format!("import {{ config }} from 'dotenv';\n\nconfig({{ quiet: true }});\n{text}"),
    )
    .unwrap();
    let (ok, stderr) = check_dir(&app);
    assert_refused(
        "env-files-migrations",
        ok,
        &stderr,
        &[(
            &format!("`config()` is not supported yet: {LOADS}"),
            "src/migrations/1700000000002-ItemIndex.ts:3:1",
        )],
    );
}
