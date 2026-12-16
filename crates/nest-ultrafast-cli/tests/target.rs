//! `nest-ultrafast build --target <platform>`: the program attached to another
//! platform's prebuilt engine, which comes from NEST_ULTRAFAST_ENGINE or the installed
//! `@nest-ultrafast/<platform>` package and must be an executable of that platform.
//! Stand-in engines (an ELF header, the engine's marker) play the real ones; the real
//! cross builds run in containers (docs/architecture.md, Distribution).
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

fn hello_world() -> String {
    repo()
        .join("difftest/apps/hello-world")
        .to_str()
        .unwrap()
        .to_owned()
}

/// A stand-in engine: the 64-bit ELF header of a static executable for `machine` (62
/// x86-64, 183 aarch64: a musl build has no loader), then the engine's marker.
fn elf_engine(machine: u16) -> Vec<u8> {
    let mut bytes = vec![0u8; 64];
    bytes[..4].copy_from_slice(b"\x7fELF");
    bytes[4] = 2; // 64-bit
    bytes[5] = 1; // little-endian
    bytes[18..20].copy_from_slice(&machine.to_le_bytes());
    bytes[32..40].copy_from_slice(&64u64.to_le_bytes()); // no program headers
    bytes[54..56].copy_from_slice(&56u16.to_le_bytes());
    bytes.extend_from_slice(&payload::MARKER_PREFIX);
    bytes.extend_from_slice(&lir::LIR_VERSION.to_le_bytes());
    bytes.push(b';');
    bytes.extend_from_slice(b"\nrest of the engine");
    bytes
}

const X64: u16 = 62;
const ARM64: u16 = 183;

/// Exit code and stderr of `cli args` with NEST_ULTRAFAST_ENGINE set to `engine` (or
/// unset) and the checkout's frontend.
fn run(cli: &Path, args: &[&str], engine: Option<&Path>) -> (Option<i32>, String) {
    let mut command = Command::new(cli);
    command
        .args(args)
        .env_remove("NEST_ULTRAFAST_FRONTEND")
        .env_remove("NEST_ULTRAFAST_RUNTIME");
    match engine {
        Some(engine) => command.env("NEST_ULTRAFAST_ENGINE", engine),
        None => command.env_remove("NEST_ULTRAFAST_ENGINE"),
    };
    let output = output(&mut command).expect("run nest-ultrafast");
    (
        output.status.code(),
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

fn cli() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_nest-ultrafast"))
}

#[test]
fn the_flag_matrix() {
    let dir = tmp("target-flags");
    let engine = dir.join("engine");
    write(&engine, elf_engine(X64));
    let app = hello_world();
    let refused: [(&[&str], &str); 6] = [
        (
            &["--target", "linux-x64-musl", "--native"],
            "error: the argument '--target <PLATFORM>' cannot be used with '--native'",
        ),
        (
            &["--target", "linux-x64-musl", "--debug"],
            "error: the argument '--target <PLATFORM>' cannot be used with '--debug'",
        ),
        (
            &["--target", "win32-x64"],
            "error: invalid value 'win32-x64' for '--target <PLATFORM>'\n  [possible values: \
             darwin-arm64, darwin-x64, linux-arm64-gnu, linux-arm64-musl, linux-x64-gnu, \
             linux-x64-musl]",
        ),
        (
            &["--target", "linux-x64"],
            "error: invalid value 'linux-x64' for '--target <PLATFORM>'",
        ),
        (
            &["--target", ""],
            "error: a value is required for '--target <PLATFORM>' but none was supplied",
        ),
        (
            &["--target"],
            "error: a value is required for '--target <PLATFORM>' but none was supplied",
        ),
    ];
    for (flags, expected) in refused {
        let mut args = vec!["build", "--app", &app];
        args.extend_from_slice(flags);
        let (code, stderr) = run(&cli(), &args, Some(&engine));
        assert_eq!(code, Some(2), "{flags:?}: {stderr}");
        assert!(stderr.starts_with(expected), "{flags:?}: {stderr}");
    }

    // `--emit` prints the program, which is the same for every platform: no engine read.
    let (code, stderr) = run(
        &cli(),
        &[
            "build",
            "--emit",
            "--target",
            "linux-arm64-gnu",
            "--app",
            &app,
        ],
        Some(Path::new("/no/engine/needed/to/emit")),
    );
    assert_eq!(code, Some(0), "{stderr}");

    // The deprecated `--engine` changes nothing.
    let out = dir.join("app");
    let (code, stderr) = run(
        &cli(),
        &[
            "build",
            "--engine",
            "--target",
            "linux-x64-musl",
            "--app",
            &app,
            "--out",
            out.to_str().unwrap(),
        ],
        Some(&engine),
    );
    assert_eq!(code, Some(0), "{stderr}");
    assert!(out.exists());
}

#[test]
fn the_engine_from_the_variable_must_be_of_the_target() {
    let dir = tmp("target-variable");
    let (x64, arm64) = (dir.join("x64-engine"), dir.join("arm64-engine"));
    write(&x64, elf_engine(X64));
    write(&arm64, elf_engine(ARM64));
    let app = hello_world();
    let out = dir.join("out/app");
    let build = |target: &str, engine: &Path| {
        run(
            &cli(),
            &[
                "build",
                "--target",
                target,
                "--app",
                &app,
                "--out",
                out.to_str().unwrap(),
            ],
            Some(engine),
        )
    };

    let (code, stderr) = build("linux-x64-musl", &x64);
    assert_eq!(code, Some(0), "{stderr}");
    let binary = std::fs::read(&out).unwrap();
    assert!(binary.starts_with(&elf_engine(X64)));
    let program = lir::decode(payload::find(&binary).unwrap()).unwrap();
    assert_eq!(program.routes[0].path, "/");
    std::fs::remove_file(&out).unwrap();

    // Another cpu, another libc, another os: refused before anything is written.
    for (target, expected) in [
        (
            "linux-arm64-musl",
            "is a linux x64 musl executable, not a linux-arm64-musl one (aarch64-unknown-linux-musl)",
        ),
        (
            "linux-x64-gnu",
            "is a linux x64 musl executable, not a linux-x64-gnu one (x86_64-unknown-linux-gnu)",
        ),
        (
            "darwin-x64",
            "is a linux x64 musl executable, not a darwin-x64 one (x86_64-apple-darwin)",
        ),
    ] {
        let (code, stderr) = build(target, &x64);
        assert_eq!(code, Some(1), "{target}: {stderr}");
        assert_eq!(
            stderr,
            format!(
                "error: the engine {} (NEST_ULTRAFAST_ENGINE) {expected}; `--target {target}` \
                 needs the {target} engine\n",
                x64.display()
            ),
            "{target}"
        );
        assert!(!out.exists(), "{target}");
    }
    let (code, stderr) = build("linux-arm64-musl", &arm64);
    assert_eq!(code, Some(0), "{stderr}");

    // Not an executable at all.
    let text = dir.join("text");
    write(
        &text,
        "#!/bin/sh\necho not an engine, but long enough to have a header......\n",
    );
    let (code, stderr) = build("linux-x64-musl", &text);
    assert_eq!(code, Some(1), "{stderr}");
    assert!(
        stderr.contains("(NEST_ULTRAFAST_ENGINE) is not an executable, not a linux-x64-musl one"),
        "{stderr}"
    );
}

/// `<root>/node_modules/{nest-ultrafast, @nest-ultrafast/test-os-cpu}` as npm installs
/// them on this machine (as in `installed.rs`); returns the installed CLI.
fn install(root: &Path) -> PathBuf {
    let main = root.join("node_modules/nest-ultrafast");
    write(
        &main.join("package.json"),
        format!(r#"{{"name":"nest-ultrafast","version":"{VERSION}"}}"#),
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
    cli
}

/// `@nest-ultrafast/<platform>` installed next to the others, with `engine`.
fn install_platform(root: &Path, platform: &str, version: &str, engine: Option<Vec<u8>>) {
    let package = root.join("node_modules/@nest-ultrafast").join(platform);
    let _ = std::fs::remove_dir_all(&package);
    write(
        &package.join("package.json"),
        format!(r#"{{"name":"@nest-ultrafast/{platform}","version":"{version}"}}"#),
    );
    if let Some(engine) = engine {
        write(&package.join("bin/nest-ultrafast-engine"), engine);
    }
}

#[test]
fn an_installed_cli_takes_the_engine_of_the_installed_target_package() {
    let root = tmp("target-installed");
    let cli = install(&root);
    let app = hello_world();
    let out = root.join("out/app");
    let build = || {
        run(
            &cli,
            &[
                "build",
                "--target",
                "linux-x64-musl",
                "--app",
                &app,
                "--out",
                out.to_str().unwrap(),
            ],
            None,
        )
    };
    let package = root.join("node_modules/@nest-ultrafast/linux-x64-musl");
    let install_command = format!(
        "`npm i --no-save --force @nest-ultrafast/linux-x64-musl@{VERSION}` (npm refuses a \
         package for another platform without `--force`; `--no-save` keeps it out of \
         package.json, where every later `npm install` would need `--force` too)"
    );

    // Not installed: npm installs only this machine's package.
    let (code, stderr) = build();
    assert_eq!(code, Some(1), "{stderr}");
    assert_eq!(
        stderr,
        format!(
            "error: `--target linux-x64-musl` needs the linux-x64-musl engine, which is in the \
             @nest-ultrafast/linux-x64-musl package, and that is not installed (npm installs \
             only this machine's): install it with {install_command}, or set \
             NEST_ULTRAFAST_ENGINE to a linux-x64-musl engine\n"
        )
    );

    // Another release.
    install_platform(
        &root,
        "linux-x64-musl",
        "0.0.0-other",
        Some(elf_engine(X64)),
    );
    let (code, stderr) = build();
    assert_eq!(code, Some(1), "{stderr}");
    assert_eq!(
        stderr,
        format!(
            "error: the @nest-ultrafast/linux-x64-musl package at {} is version 0.0.0-other, \
             but this nest-ultrafast is {VERSION}; they are released together: install it \
             with {install_command}\n",
            package.display()
        )
    );

    // Without its engine.
    install_platform(&root, "linux-x64-musl", VERSION, None);
    let (code, stderr) = build();
    assert_eq!(code, Some(1), "{stderr}");
    assert!(
        stderr.starts_with(&format!(
            "error: cannot find the nest-ultrafast engine at {}: the \
             @nest-ultrafast/linux-x64-musl package is incomplete",
            package.join("bin/nest-ultrafast-engine").display()
        )),
        "{stderr}"
    );

    // With another platform's engine in it.
    install_platform(&root, "linux-x64-musl", VERSION, Some(elf_engine(ARM64)));
    let (code, stderr) = build();
    assert_eq!(code, Some(1), "{stderr}");
    assert!(
        stderr.ends_with(
            "is a linux arm64 musl executable, not a linux-x64-musl one \
             (x86_64-unknown-linux-musl); `--target linux-x64-musl` needs the linux-x64-musl \
             engine\n"
        ),
        "{stderr}"
    );
    assert!(!out.exists());

    // Installed: the build takes it.
    install_platform(&root, "linux-x64-musl", VERSION, Some(elf_engine(X64)));
    let (code, stderr) = build();
    assert_eq!(code, Some(0), "{stderr}");
    assert!(
        stderr.contains(&format!(
            "(engine {},",
            package.join("bin/nest-ultrafast-engine").display()
        )),
        "{stderr}"
    );
    let binary = std::fs::read(&out).unwrap();
    assert!(binary.starts_with(&elf_engine(X64)));
    let program = lir::decode(payload::find(&binary).unwrap()).unwrap();
    assert_eq!(program.routes[0].path, "/");
}
