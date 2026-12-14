//! The `.catch()` handler of `bootstrap()`: its `console` lines are reproduced (the
//! startup difftest compares them with real Nest), and an argument that reads the
//! error is a located NU0006, never a line the binary silently drops: the error's
//! message and stack are Node's or Nest's text.
//!
//! Like `check.rs`, these need Node.js and `npm install` at the repository root.

use std::{
    path::{Path, PathBuf},
    process::Command,
};

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// A copy of the hello-world app under `target/` with `main` as its `src/main.ts`; its
/// `@nestjs/*` resolve from the repository's `node_modules`.
fn app_with_main(name: &str, main: &str) -> PathBuf {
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
    std::fs::write(dir.join("src/main.ts"), main).unwrap();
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

fn main_with_handler(handler: &str) -> String {
    format!(
        "import {{ NestFactory }} from '@nestjs/core';\n\
         import {{ AppModule }} from './app.module';\n\
         \n\
         const STAGE = process.env.STAGE ?? 'dev';\n\
         \n\
         async function bootstrap() {{\n\
         \x20 const app = await NestFactory.create(AppModule);\n\
         \x20 await app.listen(process.env.PORT ?? 3000);\n\
         }}\n\
         \n\
         bootstrap().catch((error) => {{\n\
         {handler}\n\
         \x20 process.exit(1);\n\
         }});\n"
    )
}

#[test]
fn console_lines_that_do_not_read_the_error_are_supported() {
    let app = app_with_main(
        "catch-console-supported",
        &main_with_handler(
            "  console.error('Fatal bootstrap error');\n  \
             console.warn(`stage ${STAGE}`, 2);\n  \
             console.log('exiting', process.env.PORT ?? 'with the default port');",
        ),
    );
    let (code, document) = check(&app);
    assert_eq!(code, Some(0), "{document}");
    assert_eq!(document["status"], "supported");
}

#[test]
fn a_console_line_that_reads_the_error_is_a_located_diagnostic() {
    let message = "the `.catch()` handler cannot read the error here: its message and stack \
                   are Node's or Nest's text, which the binary does not reproduce (it writes \
                   its own line about the failed start)";
    // The handler's line, as `main_with_handler` places it (line 12), and the column of
    // the error in it.
    for (name, line, column) in [
        ("catch-console-error", "  console.error(error);", 17),
        (
            "catch-console-error-second",
            "  console.error('Fatal bootstrap error', error);",
            42,
        ),
        (
            "catch-console-error-message",
            "  console.warn(`startup failed: ${error.message}`);",
            35,
        ),
        ("catch-console-log-stack", "  console.log(error.stack);", 15),
    ] {
        let app = app_with_main(name, &main_with_handler(line));
        let (code, document) = check(&app);
        assert_eq!(code, Some(1), "{name}: {document}");
        let diagnostics = document["diagnostics"].as_array().unwrap();
        assert_eq!(diagnostics.len(), 1, "{name}: {document}");
        let d = &diagnostics[0];
        assert_eq!(d["code"], "NU0006", "{name}");
        assert_eq!(d["message"], message, "{name}");
        assert_eq!(d["file"], "src/main.ts", "{name}");
        assert_eq!(
            (d["line"].as_u64(), d["column"].as_u64()),
            (Some(12), Some(column)),
            "{name}"
        );
    }
}

#[test]
fn a_console_method_node_writes_differently_is_a_located_diagnostic() {
    let app = app_with_main(
        "catch-console-table",
        &main_with_handler("  console.table(['a', 'b']);"),
    );
    let (code, document) = check(&app);
    assert_eq!(code, Some(1), "{document}");
    let d = &document["diagnostics"][0];
    assert_eq!(d["code"], "NU0006");
    assert_eq!(d["message"], "`console.table()` is not supported yet");
    assert_eq!(
        (d["line"].as_u64(), d["column"].as_u64()),
        (Some(12), Some(3))
    );
}
