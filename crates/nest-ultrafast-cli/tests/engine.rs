//! `nest-ultrafast build --engine` through the real TypeScript frontend: the lowered
//! program, the diagnostics of what the engine cannot run, and the payload attached to
//! the engine binary. The real engine is exercised by `node difftest/run.mjs --engine`;
//! here a stand-in file with the engine's marker plays it, so `cargo test` needs no
//! release build.
//!
//! Like `build.rs`, these need Node.js and `npm install` at the repository root.

use std::{path::PathBuf, process::Command};

use nest_ultrafast_lir::{self as lir, payload};

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn tmp(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn nest_ultrafast(args: &[&str], engine: Option<&PathBuf>) -> (bool, String, String) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_nest-ultrafast"));
    command.args(args);
    if let Some(engine) = engine {
        command.env("NEST_ULTRAFAST_ENGINE", engine);
    }
    let output = command.output().expect("run nest-ultrafast");
    (
        output.status.success(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

fn hello_world() -> String {
    repo()
        .join("difftest/apps/hello-world")
        .to_str()
        .unwrap()
        .to_owned()
}

#[test]
fn emit_prints_the_lowered_program() {
    let (success, stdout, stderr) = nest_ultrafast(
        &["build", "--engine", "--emit", "--app", &hello_world()],
        None,
    );
    assert!(success, "{stderr}");
    assert!(stdout.contains("\"irVersion\":10"), "{stdout}");
    assert!(stdout.contains("\"lirVersion\": 2"), "{stdout}");
    assert!(
        stdout.contains("\"name\": \"AppController.getHello\""),
        "{stdout}"
    );
    assert!(stdout.contains("\"op\": \"return\""), "{stdout}");
}

/// A stand-in engine: arbitrary bytes with the marker of the given LIR version.
fn fake_engine(dir: &std::path::Path, version: u32) -> PathBuf {
    let mut bytes = b"\x7fELF not really an engine\n".to_vec();
    bytes.extend_from_slice(&payload::MARKER_PREFIX);
    bytes.extend_from_slice(&version.to_le_bytes());
    bytes.push(b';');
    bytes.extend_from_slice(b"\nrest of the engine");
    let path = dir.join("engine");
    std::fs::write(&path, bytes).unwrap();
    path
}

#[test]
fn the_program_is_attached_to_a_copy_of_the_engine() {
    let dir = tmp("engine-attach");
    let engine = fake_engine(&dir, lir::LIR_VERSION);
    let out = dir.join("app");
    let (success, _, stderr) = nest_ultrafast(
        &[
            "build",
            "--engine",
            "--app",
            &hello_world(),
            "--out",
            out.to_str().unwrap(),
        ],
        Some(&engine),
    );
    assert!(success, "{stderr}");
    let binary = std::fs::read(&out).unwrap();
    let engine_bytes = std::fs::read(&engine).unwrap();
    assert!(binary.starts_with(&engine_bytes));
    let program = lir::decode(payload::find(&binary).unwrap()).unwrap();
    let paths: Vec<&str> = program.routes.iter().map(|r| r.path.as_str()).collect();
    assert_eq!(&paths[..3], ["/", "/info", "/async"]);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&out).unwrap().permissions().mode();
        assert_eq!(mode & 0o111, 0o111, "executable: {mode:o}");
    }
    // Nothing is left next to the output.
    let left: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(left.len(), 2, "{left:?}");
}

#[test]
fn an_engine_of_another_lir_version_is_refused_at_build_time() {
    let dir = tmp("engine-version");
    let engine = fake_engine(&dir, lir::LIR_VERSION + 1);
    let out = dir.join("app");
    let (success, _, stderr) = nest_ultrafast(
        &[
            "build",
            "--engine",
            "--app",
            &hello_world(),
            "--out",
            out.to_str().unwrap(),
        ],
        Some(&engine),
    );
    assert!(!success);
    assert!(stderr.contains("runs LIR version"), "{stderr}");
    assert!(!out.exists());

    let not_an_engine = dir.join("cat");
    std::fs::write(&not_an_engine, "meow").unwrap();
    let (success, _, stderr) = nest_ultrafast(
        &[
            "build",
            "--engine",
            "--app",
            &hello_world(),
            "--out",
            out.to_str().unwrap(),
        ],
        Some(&not_an_engine),
    );
    assert!(!success);
    assert!(
        stderr.contains("is not a nest-ultrafast engine"),
        "{stderr}"
    );

    let (success, _, stderr) = nest_ultrafast(
        &["build", "--engine", "--app", &hello_world()],
        Some(&dir.join("missing")),
    );
    assert!(!success);
    assert!(stderr.contains("NEST_ULTRAFAST_ENGINE"), "{stderr}");
}

/// What the native backend builds, the engine builds: guards, interceptors and
/// pipes, entities and the supported packages (the bootstrap and cache-manager apps)
/// are lowered and attached. What LIR cannot express is a located `NU0011`, which the
/// translator's tests cover (`tests/lower.rs`): no real application reaches it today.
#[test]
fn the_engine_builds_what_the_native_backend_builds() {
    let dir = tmp("engine-parity");
    let engine = fake_engine(&dir, lir::LIR_VERSION);
    for app in [
        "bootstrap",
        "cache-manager",
        "event-emitter",
        "pipeline",
        "serve-static",
    ] {
        let out = dir.join(app);
        let path = repo().join("difftest/apps").join(app);
        let (success, _, stderr) = nest_ultrafast(
            &[
                "build",
                "--engine",
                "--app",
                path.to_str().unwrap(),
                "--out",
                out.to_str().unwrap(),
            ],
            Some(&engine),
        );
        assert!(success, "{app}: {stderr}");
        assert!(out.exists(), "{app}");
    }
}

#[test]
fn debug_has_no_meaning_in_engine_mode() {
    let (success, _, stderr) = nest_ultrafast(
        &["build", "--engine", "--debug", "--app", &hello_world()],
        None,
    );
    assert!(!success);
    assert!(stderr.contains("cannot be used with"), "{stderr}");
}
