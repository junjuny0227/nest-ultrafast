//! TypeScript 5 tsconfigs: the frontend type-checks with its own TypeScript 6, but reads
//! the tsconfig of an application that installs TypeScript 5 with TypeScript 5's defaults
//! and rules (`TYPESCRIPT_5` in `frontend/lib/project.mjs`), so an application its own
//! `tsc` accepts is not stopped at NU0000. The same tsconfig with TypeScript 6 installed
//! is read as TypeScript 6 reads it.
//!
//! The fixtures were checked against the real compilers: `tsc -p tsconfig.build.json
//! --noEmit` of TypeScript 5.9.3 accepts `ts5-nest11` (TypeScript 6.0.3 does not), and
//! `tsc -p tsconfig.json --noEmit` of both accepts `ts5-composite`. The tests install only
//! `node_modules/typescript/package.json` (the version the frontend reads) beside a copy;
//! everything else resolves from the repository's `node_modules`, so like `build.rs` these
//! need Node.js and `npm install` at the repository root.

use std::{
    path::{Path, PathBuf},
    process::Command,
};

/// A copy of `tests/fixtures/<fixture>` named `name` under the test target directory (one
/// per test: they run in parallel), with TypeScript `typescript` installed (a package.json
/// only) and `@types/ts5-globals`, a global that only TypeScript 5's automatic `@types`
/// inclusion brings in.
fn installed(name: &str, fixture: &str, typescript: &str) -> PathBuf {
    let app = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}-{typescript}"));
    let _ = std::fs::remove_dir_all(&app);
    copy_dir(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(fixture),
        &app,
    );
    write(
        &app.join("node_modules/typescript/package.json"),
        &format!(r#"{{"name":"typescript","version":"{typescript}"}}"#),
    );
    write(
        &app.join("node_modules/@types/ts5-globals/package.json"),
        r#"{"name":"@types/ts5-globals","version":"1.0.0","types":"index.d.ts"}"#,
    );
    write(
        &app.join("node_modules/@types/ts5-globals/index.d.ts"),
        "declare const TS5_GLOBAL: string;\n",
    );
    app
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &to.join(entry.file_name()));
        } else {
            std::fs::copy(entry.path(), to.join(entry.file_name())).unwrap();
        }
    }
}

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// `nest-ultrafast check --json`: exit code and the JSON document.
fn check(app: &Path) -> (Option<i32>, serde_json::Value) {
    let output = Command::new(env!("CARGO_BIN_EXE_nest-ultrafast"))
        .args(["check", "--json", "--app", app.to_str().unwrap()])
        .output()
        .expect("run nest-ultrafast");
    let stdout = String::from_utf8_lossy(&output.stdout);
    let document = serde_json::from_str(&stdout).unwrap_or_else(|_| {
        panic!(
            "stdout is JSON: {stdout}{}",
            String::from_utf8_lossy(&output.stderr)
        )
    });
    (output.status.code(), document)
}

/// The TypeScript errors: `(file, line, TS code)`, and every help they carry.
fn typescript_errors(document: &serde_json::Value) -> (Vec<(String, u64, String)>, Vec<String>) {
    let diagnostics = document["diagnostics"].as_array().expect("diagnostics");
    assert!(
        diagnostics.iter().all(|d| d["code"] == "NU0000"),
        "{document:#}"
    );
    let errors = diagnostics
        .iter()
        .map(|d| {
            let message = d["message"].as_str().unwrap();
            (
                d["file"].as_str().unwrap().to_owned(),
                d["line"].as_u64().unwrap(),
                message[..message.find(':').unwrap()].to_owned(),
            )
        })
        .collect();
    let help = diagnostics
        .iter()
        .filter_map(|d| d["help"].as_str().map(str::to_owned))
        .collect();
    (errors, help)
}

fn supported(app: &Path) {
    let (code, document) = check(app);
    assert_eq!(code, Some(0), "{document:#}");
    assert_eq!(document["status"], "supported", "{document:#}");
    assert_eq!(document["routes"], 1, "{document:#}");
}

/// The tsconfig `nest new` wrote for Nest 11 (TypeScript 5): `baseUrl`, no `strict`,
/// `types`, `rootDir`, `esModuleInterop` or `moduleResolution`, and code relying on each.
#[test]
fn a_typescript_5_tsconfig_is_read_with_typescript_5_defaults() {
    supported(&installed("ts5-defaults", "ts5-nest11", "5.9.3"));
}

/// With TypeScript 6 installed, the same tsconfig is read as TypeScript 6 reads it: one
/// error for each TypeScript 5 rule `a_typescript_5_tsconfig_...` relies on.
#[test]
fn the_same_tsconfig_with_typescript_6_installed_is_read_as_typescript_6() {
    let app = installed("ts5-as-ts6", "ts5-nest11", "6.0.3");
    let (code, document) = check(&app);
    assert_eq!(code, Some(1), "{document:#}");
    let (errors, help) = typescript_errors(&document);
    let expected = [
        ("tsconfig.build.json", 1, "TS5011"), // rootDir: TS 5 inferred ./src
        ("tsconfig.build.json", 1, "TS5101"), // ignoreDeprecations: baseUrl
        ("src/legacy-script.ts", 3, "TS1212"), // alwaysStrict follows strict
        ("src/legacy.ts", 5, "TS2882"),       // noUncheckedSideEffectImports
        ("src/legacy.ts", 9, "TS2307"),       // moduleResolution node10
        ("src/legacy.ts", 11, "TS2344"),      // esModuleInterop
        ("src/legacy.ts", 16, "TS2304"),      // types: every @types package
        ("src/legacy.ts", 24, "TS2339"),      // strict
    ]
    .map(|(file, line, ts)| (file.to_owned(), line, ts.to_owned()));
    assert_eq!(errors, expected, "{document:#}");
    assert!(
        help.is_empty(),
        "a TypeScript 6 application's errors carry no help: {help:?}"
    );
}

/// TS5069: `composite` with `declarationMap` and no `rootDir` (an Nx app's tsconfig). The
/// frontend turns `composite` off to emit in memory; it keeps what `composite` implied
/// (`declaration`, rootDir at the tsconfig), whatever TypeScript the application installs.
#[test]
fn a_composite_project_with_declaration_map_type_checks_like_its_own_tsc() {
    for typescript in ["6.0.3", "5.9.3"] {
        supported(&installed("ts5-composite", "ts5-composite", typescript));
    }
}

/// An error TypeScript 5 rules do not remove (a real one here; or one TypeScript 6 reports
/// and no option turns off) stays NU0000, located, and its help names the application's
/// TypeScript and the TypeScript 5 -> 6 difference.
#[test]
fn typescript_errors_of_a_typescript_5_application_name_its_typescript() {
    let app = installed("ts5-help", "ts5-nest11", "5.9.3");
    write(
        &app.join("src/broken.ts"),
        "export const count: number = 'one';\n",
    );
    let (code, document) = check(&app);
    assert_eq!(code, Some(1), "{document:#}");
    let (errors, help) = typescript_errors(&document);
    assert_eq!(
        errors,
        [("src/broken.ts".to_owned(), 1, "TS2322".to_owned())]
    );
    assert_eq!(
        help,
        [
            "the application installs TypeScript 5.9.3: nest-ultrafast type-checks with \
          TypeScript 6.0.3, reading the tsconfig with TypeScript 5's defaults and rules; if the \
          application's own `tsc` does not report this error, it comes from a TypeScript 5 -> 6 \
          difference no compiler option turns off"
        ]
    );
}

/// No `typescript` installed: read as the frontend's own TypeScript (6), and said so.
#[test]
fn without_typescript_installed_the_help_says_so() {
    // Outside the repository, whose node_modules has TypeScript 6.
    let app = std::env::temp_dir().join(format!(
        "nest-ultrafast-no-typescript-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&app);
    write(
        &app.join("tsconfig.json"),
        r#"{ "compilerOptions": { "types": [] } }"#,
    );
    write(&app.join("src/main.ts"), "const count: number = 'one';\n");
    let (code, document) = check(&app);
    std::fs::remove_dir_all(&app).unwrap();
    assert_eq!(code, Some(1), "{document:#}");
    let (errors, help) = typescript_errors(&document);
    assert_eq!(errors, [("src/main.ts".to_owned(), 1, "TS2322".to_owned())]);
    assert_eq!(
        help,
        [
            "no `typescript` is installed for the application: nest-ultrafast type-checks with \
          its own TypeScript 6.0.3 and its defaults"
        ]
    );
}
