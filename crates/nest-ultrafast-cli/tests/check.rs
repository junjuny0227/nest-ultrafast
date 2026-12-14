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
            "error[NU0003]: `@Req` is not supported yet\n  --> src/cats.controller.ts:20:9\n"
        ),
        "{stderr}"
    );
    assert!(stderr.ends_with("(10 errors)\n"), "{stderr}");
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
