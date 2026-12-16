//! The CLI as npm installs it: `bin/nest-ultrafast` of an `@nest-ultrafast/<platform>`
//! package, the engine next to it and the frontend in the `nest-ultrafast` package, with
//! none of the `NEST_ULTRAFAST_*` variables set. The scratch install links the checkout's
//! `frontend/` (whose `typescript` resolves from the checkout) and uses a stand-in engine.
//! The real packages are exercised by `scripts/npm/pack.mjs` and a local registry
//! (docs/architecture.md, Distribution).
//!
//! Like `build.rs`, these need Node.js and `npm install` at the repository root.
#![cfg(unix)]

use std::{
    io::ErrorKind,
    path::{Path, PathBuf},
    process::{Command, Output},
};

use nest_ultrafast_lir::{self as lir, payload};

const VERSION: &str = env!("CARGO_PKG_VERSION");

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}

fn tmp(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
}

fn write(path: &Path, contents: impl AsRef<[u8]>) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, contents).unwrap();
}

/// `<root>/node_modules/{nest-ultrafast, @nest-ultrafast/test-os-cpu}`; returns the
/// installed CLI.
fn install(root: &Path, main_version: &str, engine: bool) -> PathBuf {
    let main = root.join("node_modules/nest-ultrafast");
    write(
        &main.join("package.json"),
        format!(r#"{{"name":"nest-ultrafast","version":"{main_version}"}}"#),
    );
    std::os::unix::fs::symlink(repo().join("frontend"), main.join("frontend")).unwrap();

    let platform = root.join("node_modules/@nest-ultrafast/test-os-cpu");
    write(
        &platform.join("package.json"),
        format!(r#"{{"name":"@nest-ultrafast/test-os-cpu","version":"{VERSION}"}}"#),
    );
    let cli = platform.join("bin/nest-ultrafast");
    std::fs::create_dir_all(cli.parent().unwrap()).unwrap();
    std::fs::copy(env!("CARGO_BIN_EXE_nest-ultrafast"), &cli).unwrap();
    if engine {
        // A stand-in with the engine's marker, as in `engine.rs`.
        let mut bytes = b"\x7fELF not really an engine\n".to_vec();
        bytes.extend_from_slice(&payload::MARKER_PREFIX);
        bytes.extend_from_slice(&lir::LIR_VERSION.to_le_bytes());
        bytes.push(b';');
        write(&platform.join("bin/nest-ultrafast-engine"), bytes);
    }
    cli
}

fn run(cli: &Path, args: &[&str]) -> (bool, String) {
    let mut command = Command::new(cli);
    command.args(args);
    for variable in [
        "NEST_ULTRAFAST_FRONTEND",
        "NEST_ULTRAFAST_ENGINE",
        "NEST_ULTRAFAST_RUNTIME",
    ] {
        command.env_remove(variable);
    }
    let output = output(&mut command).expect("run the installed nest-ultrafast");
    (
        output.status.success(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

/// `command.output()`, retried while Linux answers ETXTBSY: the CLI was copied just
/// before, and a test running in parallel can fork while it still holds the copy's write
/// descriptor (closed only when that child execs), so exec briefly sees a busy file.
fn output(command: &mut Command) -> std::io::Result<Output> {
    let mut attempts = 0;
    loop {
        match command.output() {
            Err(error) if error.kind() == ErrorKind::ExecutableFileBusy && attempts < 50 => {
                attempts += 1;
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            result => return result,
        }
    }
}

fn hello_world() -> String {
    repo()
        .join("difftest/apps/hello-world")
        .to_str()
        .unwrap()
        .to_owned()
}

#[test]
fn an_installed_cli_builds_with_the_engine_and_frontend_of_its_packages() {
    let root = tmp("installed-build");
    let cli = install(&root, VERSION, true);
    let out = root.join("out/app");
    let (success, stderr) = run(
        &cli,
        &[
            "build",
            "--app",
            &hello_world(),
            "--out",
            out.to_str().unwrap(),
        ],
    );
    assert!(success, "{stderr}");
    let engine = root.join("node_modules/@nest-ultrafast/test-os-cpu/bin/nest-ultrafast-engine");
    assert!(
        stderr.contains(&format!("(engine {},", engine.display())),
        "{stderr}"
    );
    let program = lir::decode(payload::find(&std::fs::read(&out).unwrap()).unwrap()).unwrap();
    assert_eq!(program.routes[0].path, "/");

    // `--native` needs the runtime's sources, which npm does not ship: a clear error after
    // the application's own checks, no cargo run.
    let (success, stderr) = run(&cli, &["build", "--native", "--app", &hello_world()]);
    assert!(!success);
    assert!(
        stderr.starts_with(
            "error: `--native` compiles the application against the Rust sources of the \
             runtime crate, which the npm package does not ship"
        ),
        "{stderr}"
    );
}

#[test]
fn an_installed_cli_refuses_a_missing_engine_and_another_main_version() {
    let root = tmp("installed-no-engine");
    let cli = install(&root, VERSION, false);
    let (success, stderr) = run(&cli, &["build", "--app", &hello_world()]);
    assert!(!success);
    assert!(
        stderr.contains("the @nest-ultrafast/test-os-cpu package is incomplete"),
        "{stderr}"
    );

    let root = tmp("installed-other-version");
    let cli = install(&root, "0.0.0-other", true);
    let (success, stderr) = run(&cli, &["build", "--app", &hello_world()]);
    assert!(!success);
    assert!(
        stderr.contains("is version 0.0.0-other, but @nest-ultrafast/test-os-cpu is"),
        "{stderr}"
    );
}
