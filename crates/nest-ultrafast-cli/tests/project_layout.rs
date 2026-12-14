//! Project layouts `nest build` reads and the frontend must read the same way
//! (`frontend/lib/project.mjs`, "Which tsconfig, which entry file"):
//!
//! - a solution-style tsconfig.json (`files: []` and `references`, as Nx writes): the
//!   program is the referenced project that holds the entry file;
//! - nest-cli.json's `entryFile`, a path in the BUILD OUTPUT, mapped back to its source;
//! - a Nest monorepo: `--app apps/<name>` reads that project as `nest build <name>` does,
//!   `--app` at the workspace its default project;
//! - `compilerOptions.tsConfigPath` before tsconfig.build.json.
//!
//! The fixtures were checked against the real tools (@nestjs/cli 12.0.15, TypeScript 6.0.3):
//! `tsc -b` builds `layout-solution` (src/main.ts from tsconfig.app.json to dist/main.js);
//! `nest start` in `layout-entry-output/backend` runs dist/backend/src/main.js and maps one
//! route; in `layout-monorepo`, `nest start admin` maps the admin project's two routes and
//! `nest start` the gateway's one. Like `build.rs`, these need Node.js and `npm install` at
//! the repository root, whose `node_modules` the copies resolve from.

use std::{
    path::{Path, PathBuf},
    process::Command,
};

/// A copy of `tests/fixtures/<fixture>` named `name` under the test target directory (one
/// per test: they run in parallel).
fn copy(name: &str, fixture: &str) -> PathBuf {
    let app = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("layout-{name}"));
    let _ = std::fs::remove_dir_all(&app);
    copy_dir(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(fixture),
        &app,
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

/// Supported, with `routes` routes: which program was read.
fn supported(app: &Path, routes: u64) {
    let (code, document) = check(app);
    assert_eq!(code, Some(0), "{document:#}");
    assert_eq!(document["status"], "supported", "{document:#}");
    assert_eq!(document["routes"], routes, "{document:#}");
}

/// The single diagnostic: `(code, file, message, help)`.
fn only_diagnostic(app: &Path) -> (String, String, String, String) {
    let (code, document) = check(app);
    assert_eq!(code, Some(1), "{document:#}");
    let diagnostics = document["diagnostics"].as_array().expect("diagnostics");
    assert_eq!(diagnostics.len(), 1, "{document:#}");
    let field = |name: &str| diagnostics[0][name].as_str().unwrap_or_default().to_owned();
    (
        field("code"),
        field("file"),
        field("message"),
        field("help"),
    )
}

/// tsconfig.json is a solution: tsconfig.spec.json (listed first) does not hold src/main.ts,
/// tsconfig.app.json does, so its program is read.
#[test]
fn a_solution_tsconfig_reads_the_referenced_project_holding_the_entry_file() {
    supported(&copy("solution", "layout-solution"), 1);
}

/// Only the entry's project is type-checked, as `nest build`/`nx build` of the application
/// compile only it: an error in the spec project does not stop the application.
#[test]
fn a_solution_does_not_type_check_projects_without_the_entry_file() {
    let app = copy("solution-spec-error", "layout-solution");
    write(
        &app.join("src/broken.spec.ts"),
        "export const count: number = 'one';\n",
    );
    supported(&app, 1);
}

/// An error in the entry's project is reported, located, from that project's program.
#[test]
fn a_solution_reports_the_type_errors_of_the_entry_project() {
    let app = copy("solution-app-error", "layout-solution");
    write(
        &app.join("src/broken.ts"),
        "export const count: number = 'one';\n",
    );
    let (code, file, message, _) = only_diagnostic(&app);
    assert_eq!((code.as_str(), file.as_str()), ("NU0000", "src/broken.ts"));
    assert!(message.starts_with("TS2322:"), "{message}");
}

/// No referenced project holds the entry file: NU0008 names every one tried.
#[test]
fn a_solution_without_the_entry_file_names_the_projects_it_tried() {
    let app = copy("solution-no-entry", "layout-solution");
    std::fs::rename(app.join("src/main.ts"), app.join("src/server.ts")).unwrap();
    let (code, file, message, _) = only_diagnostic(&app);
    assert_eq!((code.as_str(), file.as_str()), ("NU0008", "src/main.ts"));
    assert_eq!(
        message,
        "entry file src/main.ts is not part of the program of any project tsconfig.json \
         references (tsconfig.spec.json, tsconfig.app.json)"
    );
}

/// `entryFile: "backend/src/main"` with `rootDir: ".."`: `nest start` runs
/// dist/backend/src/main.js, the output of backend/src/main.ts (not src/backend/src/main.ts).
#[test]
fn an_entry_file_in_the_build_output_maps_back_to_its_source() {
    supported(
        &copy("entry-output", "layout-entry-output").join("backend"),
        1,
    );
}

/// An entryFile that names no output: NU0008, and its help says which JavaScript files
/// `nest start` would look for.
#[test]
fn an_entry_file_no_source_compiles_to_is_reported_with_the_output_paths() {
    let app = copy("entry-output-missing", "layout-entry-output").join("backend");
    write(
        &app.join("nest-cli.json"),
        r#"{ "sourceRoot": "src", "entryFile": "backend/src/server" }"#,
    );
    let (code, file, message, help) = only_diagnostic(&app);
    assert_eq!(
        (code.as_str(), file.as_str()),
        ("NU0008", "src/backend/src/server.ts")
    );
    assert_eq!(
        message,
        "entry file src/backend/src/server.ts is not part of the TypeScript program"
    );
    assert!(
        help.ends_with(
            "`nest start` runs dist/src/backend/src/server.js, else \
             dist/backend/src/server.js, and no source file compiles to either"
        ),
        "{help}"
    );
}

/// `--app apps/admin` in a Nest monorepo: the admin project (two routes), read from the
/// workspace with its own tsConfigPath and sourceRoot, as `nest build admin` does.
#[test]
fn a_monorepo_project_directory_reads_that_project() {
    let workspace = copy("monorepo-admin", "layout-monorepo");
    supported(&workspace.join("apps/admin"), 2);
    supported(&workspace.join("apps/gateway"), 1);
}

/// `--app` at the workspace: its top-level values, the default project (gateway, one route),
/// as `nest build` without a name.
#[test]
fn a_monorepo_workspace_reads_its_default_project() {
    supported(&copy("monorepo-default", "layout-monorepo"), 1);
}

/// `compilerOptions.tsConfigPath` wins over tsconfig.build.json (here one that would fail),
/// and one that does not exist is NU0008, not a fallback to another tsconfig.
#[test]
fn ts_config_path_is_read_before_tsconfig_build_json() {
    let workspace = copy("ts-config-path", "layout-monorepo");
    write(
        &workspace.join("tsconfig.build.json"),
        r#"{ "extends": "./tsconfig.json", "files": ["broken.ts"] }"#,
    );
    write(
        &workspace.join("broken.ts"),
        "export const count: number = 'one';\n",
    );
    supported(&workspace, 1);

    let nest_cli = workspace.join("nest-cli.json");
    let config = std::fs::read_to_string(&nest_cli).unwrap().replace(
        "\"tsConfigPath\": \"apps/gateway/tsconfig.app.json\"\n  },\n  \"projects\"",
        "\"tsConfigPath\": \"apps/gateway/tsconfig.missing.json\"\n  },\n  \"projects\"",
    );
    assert!(config.contains("tsconfig.missing.json"));
    std::fs::write(&nest_cli, config).unwrap();
    let (code, file, message, _) = only_diagnostic(&workspace);
    assert_eq!(
        (code.as_str(), file.as_str()),
        ("NU0008", "apps/gateway/tsconfig.missing.json")
    );
    assert_eq!(
        message,
        "apps/gateway/tsconfig.missing.json, the tsconfig nest-cli.json names, does not exist"
    );
}
