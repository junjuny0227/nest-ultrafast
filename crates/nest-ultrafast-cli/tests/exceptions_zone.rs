//! Nest's `ExceptionsZone` (M16): a `try` around a call whose refusal at startup stands
//! for a throw Node would let the application catch is a located NU0006, under
//! `abortOnError: false` for a method of the application, always for code outside the
//! zone; `difftest/startup.mjs` (`zone-*` apps) compares what the binary does at such a
//! throw without a `try` with real Nest.
//!
//! Like `check.rs`, these need Node.js and `npm install` at the repository root.

use std::{
    path::{Path, PathBuf},
    process::Command,
};

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// A copy of the hello-world app under `target/` with `files` (`main.ts` and others)
/// in its `src/`; its `@nestjs/*` resolve from the repository's `node_modules`.
fn app_with(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    let source = repo().join("difftest/apps/hello-world");
    std::fs::create_dir_all(dir.join("src")).unwrap();
    for entry in std::fs::read_dir(source.join("src")).unwrap() {
        let entry = entry.unwrap();
        std::fs::copy(entry.path(), dir.join("src").join(entry.file_name())).unwrap();
    }
    for file in ["package.json", "tsconfig.json"] {
        std::fs::copy(source.join(file), dir.join(file)).unwrap();
    }
    for (file, text) in files {
        std::fs::write(dir.join("src").join(file), text).unwrap();
    }
    dir
}

/// `check --json`: the exit code and the document.
fn check(app: &Path) -> (Option<i32>, serde_json::Value) {
    let output = Command::new(env!("CARGO_BIN_EXE_nest-ultrafast"))
        .args(["check", "--json", "--app", app.to_str().unwrap()])
        .env("NEST_ULTRAFAST_ENGINE", "/no/engine/for/check")
        .env("NEST_ULTRAFAST_RUNTIME", "/no/runtime/for/check")
        .env("CARGO", "/no/cargo/for/check")
        .env_remove("NEST_ULTRAFAST_FRONTEND")
        .output()
        .expect("run nest-ultrafast");
    let stdout = String::from_utf8_lossy(&output.stdout);
    (
        output.status.code(),
        serde_json::from_str(&stdout).expect("stdout is JSON"),
    )
}

/// The diagnostics' `(code, line, column, message)`.
fn located(document: &serde_json::Value) -> Vec<(String, u64, u64, String)> {
    document["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| {
            assert_eq!(d["file"], "src/main.ts", "{d}");
            (
                d["code"].as_str().unwrap().to_owned(),
                d["line"].as_u64().unwrap(),
                d["column"].as_u64().unwrap(),
                d["message"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

/// A bootstrap with `options`, an `app.set()` in a `try`/`catch` and a helper of another
/// file that calls `app.useBodyParser()` in a `try`/`finally`.
fn zoned_main(options: &str) -> String {
    format!(
        "import {{ NestFactory }} from '@nestjs/core';\n\
         import {{ NestExpressApplication }} from '@nestjs/platform-express';\n\
         import {{ AppModule }} from './app.module';\n\
         import {{ setup }} from './setup';\n\
         \n\
         async function bootstrap() {{\n\
         \x20 const app = await NestFactory.create<NestExpressApplication>(AppModule, {options});\n\
         \x20 try {{\n\
         \x20   app.set('trust proxy', process.env.PROXIES ?? 'loopback');\n\
         \x20 }} catch {{\n\
         \x20   console.error('bad proxies');\n\
         \x20 }}\n\
         \x20 try {{\n\
         \x20   setup(app);\n\
         \x20 }} finally {{\n\
         \x20   console.log('set up');\n\
         \x20 }}\n\
         \x20 await app.listen(process.env.PORT ?? 3000);\n\
         }}\n\
         bootstrap();\n"
    )
}

const SETUP: &str = "import { NestExpressApplication } from '@nestjs/platform-express';\n\
                     \n\
                     export function setup(app: NestExpressApplication): void {\n\
                     \x20 app.useBodyParser('json', { limit: process.env.LIMIT ?? '1kb' });\n\
                     }\n";

#[test]
fn a_try_around_a_method_that_may_throw_is_refused_under_abort_on_error_false() {
    let app = app_with(
        "zone-try-rethrow",
        &[
            ("main.ts", &zoned_main("{ abortOnError: false }")),
            ("setup.ts", SETUP),
        ],
    );
    let (code, document) = check(&app);
    assert_eq!(code, Some(1), "{document}");
    let tail =
        "is not supported: under `abortOnError: false`, Nest's `ExceptionsZone` rethrows what ";
    let end = " to the application, and its `catch` or `finally` gets it, while nest-ultrafast \
               refuses such a value when the binary starts, a refusal no `catch` gets";
    assert_eq!(
        located(&document),
        [
            (
                "NU0006".to_owned(),
                9,
                5,
                format!(
                    "`app.set()` inside a `try` {tail}Express throws for a value it refuses (a \
                     `trust proxy` address proxy-addr refuses, an unknown `etag` or `query \
                     parser` value){end}"
                )
            ),
            (
                "NU0006".to_owned(),
                14,
                5,
                format!(
                    "a call inside a `try` that reaches `app.useBodyParser()` (src/setup.ts:4:3) \
                     {tail}body-parser throws for options it refuses (an invalid `limit`, ...){end}"
                )
            ),
        ]
    );
}

#[test]
fn the_same_try_is_supported_under_abort_on_error_true() {
    // Nest's default ends the process with status 1 at the throw, before any `catch`
    // runs, and so does the binary.
    for (name, options) in [
        ("zone-try-default", "{ bufferLogs: true }"),
        ("zone-try-abort", "{ abortOnError: true }"),
    ] {
        let app = app_with(
            name,
            &[("main.ts", &zoned_main(options)), ("setup.ts", SETUP)],
        );
        let (code, document) = check(&app);
        assert_eq!(code, Some(0), "{name}: {document}");
        assert_eq!(document["status"], "supported", "{name}");
    }
}

#[test]
fn a_try_around_a_throw_outside_the_zone_is_refused_whatever_abort_on_error_is() {
    let main = "import { NestFactory } from '@nestjs/core';\n\
                import { NestExpressApplication } from '@nestjs/platform-express';\n\
                import { json } from 'express';\n\
                import { AppModule } from './app.module';\n\
                \n\
                async function bootstrap() {\n\
                \x20 const app = await NestFactory.create<NestExpressApplication>(AppModule);\n\
                \x20 try {\n\
                \x20   app.use(json({ limit: process.env.LIMIT }));\n\
                \x20   app.getHttpAdapter().getInstance().set('trust proxy', process.env.PROXIES);\n\
                \x20 } catch {\n\
                \x20   console.error('bad options');\n\
                \x20 }\n\
                \x20 await app.listen(process.env.PORT ?? 3000);\n\
                }\n\
                bootstrap();\n";
    let app = app_with("zone-try-outside", &[("main.ts", main)]);
    let (code, document) = check(&app);
    assert_eq!(code, Some(1), "{document}");
    let end = ", and its `catch` or `finally` gets it, while nest-ultrafast refuses such a value \
               when the binary starts, a refusal no `catch` gets";
    assert_eq!(
        located(&document),
        [
            (
                "NU0006".to_owned(),
                9,
                13,
                format!(
                    "`json()` inside a `try` is not supported: `json()` runs outside Nest's \
                     `ExceptionsZone`, so what body-parser throws for options it refuses (an \
                     invalid `limit`, ...) reaches the application{end}"
                )
            ),
            (
                "NU0006".to_owned(),
                10,
                5,
                format!(
                    "the Express instance's `set()` inside a `try` is not supported: the Express \
                     instance's `set()` runs outside Nest's `ExceptionsZone`, so what Express \
                     throws for a value it refuses (a `trust proxy` address proxy-addr refuses, \
                     an unknown `etag` or `query parser` value) reaches the application{end}"
                )
            ),
        ]
    );
}
