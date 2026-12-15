//! `nest-ultrafast build` in engine mode (the default) through the real TypeScript
//! frontend: the lowered program, the payload attached to the engine binary and the
//! flags that choose the backend. The real engine is exercised by `node difftest/run.mjs`;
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
        &["build", "--emit", "--app", &hello_world()],
        Some(&PathBuf::from("/no/engine/needed/to/emit")),
    );
    assert!(success, "{stderr}");
    assert!(stdout.contains("\"irVersion\":19"), "{stdout}");
    assert!(stdout.contains("\"lirVersion\": 13"), "{stdout}");
    assert!(
        stdout.contains("\"name\": \"AppController.getHello\""),
        "{stdout}"
    );
    assert!(stdout.contains("\"op\": \"return\""), "{stdout}");
    assert!(!stdout.contains("fn get_hello("), "{stdout}");

    // `--native` prints the IR and the Rust printed from the same program instead.
    let (success, stdout, stderr) = nest_ultrafast(
        &["build", "--native", "--emit", "--app", &hello_world()],
        None,
    );
    assert!(success, "{stderr}");
    assert!(stdout.contains("\"irVersion\":19"), "{stdout}");
    assert!(stdout.contains("fn get_hello("), "{stdout}");
    assert!(!stdout.contains("\"lirVersion\""), "{stdout}");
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
}

/// An engine the variable names but that is not there fails the build; the message for
/// an empty default location is a unit test in `src/paths.rs`.
#[test]
fn an_engine_variable_naming_no_file_fails_the_build() {
    let dir = tmp("engine-missing");
    let missing = dir.join("missing");
    let out = dir.join("app");
    let (success, _, stderr) = nest_ultrafast(
        &[
            "build",
            "--app",
            &hello_world(),
            "--out",
            out.to_str().unwrap(),
        ],
        Some(&missing),
    );
    assert!(!success);
    assert!(
        stderr.contains(&format!(
            "error: cannot find the nest-ultrafast engine at {}: NEST_ULTRAFAST_ENGINE names no file",
            missing.display()
        )),
        "{stderr}"
    );
    assert!(stderr.contains("--native"), "{stderr}");
    assert!(!out.exists());
}

/// `--engine`, from when engine mode was opt-in, still builds the same binary.
#[test]
fn engine_is_an_accepted_alias_of_the_default() {
    let dir = tmp("engine-alias");
    let engine = fake_engine(&dir, lir::LIR_VERSION);
    let app = hello_world();
    let mut built = Vec::new();
    for flags in [&[][..], &["--engine"][..]] {
        let out = dir.join(format!("app{}", built.len()));
        let mut args = vec!["build"];
        args.extend_from_slice(flags);
        args.extend(["--app", &app, "--out", out.to_str().unwrap()]);
        let (success, _, stderr) = nest_ultrafast(&args, Some(&engine));
        assert!(success, "{flags:?}: {stderr}");
        assert!(stderr.contains("(engine "), "{flags:?}: {stderr}");
        built.push(std::fs::read(&out).unwrap());
    }
    assert_eq!(built[0], built[1]);
}

#[test]
fn engine_and_native_cannot_be_combined() {
    let (success, _, stderr) = nest_ultrafast(
        &["build", "--engine", "--native", "--app", &hello_world()],
        None,
    );
    assert!(!success);
    assert!(
        stderr.contains("'--engine' cannot be used with '--native'"),
        "{stderr}"
    );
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

/// `--debug` chooses the cargo profile, so it needs `--native`.
#[test]
fn debug_has_no_meaning_in_engine_mode() {
    let cases: [(&[&str], &str); 2] = [
        (
            &["--debug"],
            "error: the following required arguments were not provided:\n  --native\n",
        ),
        (
            &["--engine", "--debug"],
            "error: the argument '--engine' cannot be used with '--debug'",
        ),
    ];
    let app = hello_world();
    for (flags, expected) in cases {
        let mut args = vec!["build"];
        args.extend_from_slice(flags);
        args.extend(["--app", &app]);
        let (success, _, stderr) = nest_ultrafast(&args, None);
        assert!(!success, "{flags:?}");
        assert!(stderr.contains(expected), "{flags:?}: {stderr}");
    }
}
