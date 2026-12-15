//! `nest-ultrafast check`: what `build` reports, without building. The diagnostics are
//! compared with `build`'s word for word; the exit status says supported (0),
//! unsupported (1) or that nest-ultrafast could not look (2).
//!
//! Like `build.rs`, these need Node.js and `npm install` at the repository root.

use std::{
    path::{Path, PathBuf},
    process::Command,
};

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn fixture(name: &str) -> String {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
        .to_str()
        .unwrap()
        .to_owned()
}

/// Exit code, stdout, stderr. No engine and no cargo exist for these runs, so a `check`
/// that reached for either would fail.
fn nest_ultrafast(args: &[&str], frontend: Option<&str>) -> (Option<i32>, String, String) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_nest-ultrafast"));
    command
        .args(args)
        .env("NEST_ULTRAFAST_ENGINE", "/no/engine/for/check")
        .env("NEST_ULTRAFAST_RUNTIME", "/no/runtime/for/check")
        .env("CARGO", "/no/cargo/for/check");
    match frontend {
        Some(frontend) => command.env("NEST_ULTRAFAST_FRONTEND", frontend),
        None => command.env_remove("NEST_ULTRAFAST_FRONTEND"),
    };
    let output = command.output().expect("run nest-ultrafast");
    (
        output.status.code(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

/// A copy of the hello-world app (sources and configuration only) under `target/`,
/// whose `@nestjs/*` resolve from the repository's `node_modules`.
fn hello_world_copy(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    let source = repo().join("difftest/apps/hello-world");
    copy_dir(&source.join("src"), &dir.join("src"));
    for file in ["package.json", "tsconfig.json"] {
        std::fs::copy(source.join(file), dir.join(file)).unwrap();
    }
    dir
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        std::fs::copy(entry.path(), to.join(entry.file_name())).unwrap();
    }
}

#[test]
fn a_supported_application_gets_a_summary_and_nothing_is_built() {
    let app = hello_world_copy("check-supported");
    let before = std::fs::read_dir(&app).unwrap().count();
    let (code, stdout, stderr) = nest_ultrafast(&["check", "--app", app.to_str().unwrap()], None);
    assert_eq!(code, Some(0), "{stderr}");
    assert_eq!(stdout, "");
    assert_eq!(
        stderr,
        format!(
            "nest-ultrafast: {} is supported (1 module, 3 controllers, 0 providers, 13 \
             routes); `nest-ultrafast build` builds it\n",
            app.canonicalize().unwrap().display()
        )
    );
    // No dist/, no .nest-ultrafast/ project.
    assert_eq!(std::fs::read_dir(&app).unwrap().count(), before);

    // The supported packages are named.
    let cache_manager = repo().join("difftest/apps/cache-manager");
    let (code, _, stderr) =
        nest_ultrafast(&["check", "--app", cache_manager.to_str().unwrap()], None);
    assert_eq!(code, Some(0), "{stderr}");
    assert!(
        stderr.contains("; packages: @nestjs/cache-manager)"),
        "{stderr}"
    );
}

#[test]
fn an_unsupported_application_gets_the_diagnostics_build_prints() {
    // Frontend diagnostics, wiring errors Nest would raise at startup, and package usage.
    for name in [
        "unsupported",
        "unsupported-pipeline",
        "wiring/missing-provider",
        "unsupported-packages",
    ] {
        let app = fixture(name);
        let (code, check_out, check_err) = nest_ultrafast(&["check", "--app", &app], None);
        assert_eq!(code, Some(1), "{name}: {check_err}");
        assert_eq!(check_out, "", "{name}");
        assert!(check_err.contains("  --> src/"), "{name}: {check_err}");
        let (build_code, _, build_err) = nest_ultrafast(&["build", "--app", &app], None);
        assert_eq!(build_code, Some(1), "{name}: {build_err}");
        assert_eq!(check_err, build_err, "{name}");
    }
    // Every location of the fixture `build.rs` checks, as in a build.
    let (_, _, stderr) = nest_ultrafast(&["check", "--app", &fixture("unsupported")], None);
    assert!(
        stderr.contains(
            "error[NU0003]: `@Next` is not supported yet\n  --> src/cats.controller.ts:20:9\n"
        ),
        "{stderr}"
    );
    assert!(stderr.ends_with("(9 errors)\n"), "{stderr}");
}

fn check_json(app: &str, frontend: Option<&str>) -> (Option<i32>, serde_json::Value) {
    let (code, stdout, stderr) = nest_ultrafast(&["check", "--json", "--app", app], frontend);
    assert_eq!(stderr, "", "--json prints nothing on stderr");
    assert_eq!(stdout.lines().count(), 1, "one JSON document: {stdout}");
    (code, serde_json::from_str(&stdout).expect("stdout is JSON"))
}

#[test]
fn json_output_has_the_outcome_the_text_has() {
    // Supported: the counts of the text summary, as numbers.
    let app = hello_world_copy("check-json-supported");
    let (code, document) = check_json(app.to_str().unwrap(), None);
    assert_eq!(code, Some(0));
    assert_eq!(
        document,
        serde_json::json!({ "status": "supported", "modules": 1, "controllers": 3,
                            "providers": 0, "routes": 13, "packages": [] })
    );
    let cache_manager = repo().join("difftest/apps/cache-manager");
    let (_, document) = check_json(cache_manager.to_str().unwrap(), None);
    assert_eq!(
        document["packages"],
        serde_json::json!(["@nestjs/cache-manager"])
    );

    // Unsupported: every diagnostic the text prints, in its order, with the stage that
    // found them (the frontend, or the wiring check that runs only after it).
    for (name, stage) in [
        ("unsupported", "frontend"),
        ("unsupported-packages", "frontend"),
        ("wiring/missing-provider", "wiring"),
    ] {
        let app = fixture(name);
        let (code, document) = check_json(&app, None);
        assert_eq!(code, Some(1), "{name}");
        assert_eq!(document["status"], "unsupported", "{name}");
        assert_eq!(document["stage"], stage, "{name}");
        let (_, _, text) = nest_ultrafast(&["check", "--app", &app], None);
        let items = document["diagnostics"].as_array().unwrap();
        let heads: Vec<String> = items
            .iter()
            .map(|d| {
                format!(
                    "error[{}]: {}\n  --> {}:{}:{}\n",
                    d["code"].as_str().unwrap(),
                    d["message"].as_str().unwrap(),
                    d["file"].as_str().unwrap(),
                    d["line"],
                    d["column"]
                )
            })
            .collect();
        let mut rest = text.as_str();
        for head in &heads {
            let at = rest
                .find(head.as_str())
                .unwrap_or_else(|| panic!("{name}: {head} in {text}"));
            rest = &rest[at + head.len()..];
        }
        let n = items.len();
        assert!(
            rest.ends_with(&format!("({n} error{})\n", if n == 1 { "" } else { "s" })),
            "{name}: {text}"
        );
    }
    // The location the text test above checks.
    let (_, document) = check_json(&fixture("unsupported"), None);
    let req = document["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["code"] == "NU0003" && d["line"] == 20)
        .expect("the @Next diagnostic");
    assert_eq!(req["message"], "`@Next` is not supported yet");
    assert_eq!(req["file"], "src/cats.controller.ts");
    assert_eq!(req["column"], 9);

    // An environment error is a document too, with the same exit status 2.
    let (code, document) = check_json("/no/such/app", None);
    assert_eq!(code, Some(2));
    assert_eq!(document["status"], "error");
    assert!(
        document["error"]
            .as_str()
            .unwrap()
            .starts_with("no application at /no/such/app"),
        "{document}"
    );
    let hello_world = repo().join("difftest/apps/hello-world");
    let (code, document) = check_json(hello_world.to_str().unwrap(), Some("/no/frontend.mjs"));
    assert_eq!(code, Some(2));
    assert_eq!(document["status"], "error");
    assert!(
        document["error"]
            .as_str()
            .unwrap()
            .starts_with("cannot find the frontend at /no/frontend.mjs"),
        "{document}"
    );
}

#[test]
fn usage_and_environment_errors_exit_with_2() {
    let (code, _, stderr) = nest_ultrafast(&["check", "--app", "/no/such/app"], None);
    assert_eq!(code, Some(2), "{stderr}");
    assert!(
        stderr.starts_with("error: no application at /no/such/app"),
        "{stderr}"
    );

    let hello_world = repo().join("difftest/apps/hello-world");
    let (code, _, stderr) = nest_ultrafast(
        &["check", "--app", hello_world.to_str().unwrap()],
        Some("/no/frontend.mjs"),
    );
    assert_eq!(code, Some(2), "{stderr}");
    assert!(
        stderr.starts_with(
            "error: cannot find the frontend at /no/frontend.mjs: NEST_ULTRAFAST_FRONTEND \
             names no file"
        ),
        "{stderr}"
    );

    // Build-only flags are usage errors (clap's status 2).
    for flag in ["--native", "--out=x", "--target=linux-x64-musl"] {
        let (code, _, stderr) = nest_ultrafast(&["check", flag], None);
        assert_eq!(code, Some(2), "{flag}: {stderr}");
        assert!(stderr.contains("unexpected argument"), "{flag}: {stderr}");
    }
}
