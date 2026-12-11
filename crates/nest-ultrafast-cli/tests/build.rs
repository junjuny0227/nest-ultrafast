//! End-to-end checks of `nest-ultrafast build` through the real TypeScript frontend.
//!
//! These need Node.js and `npm install` at the repository root (for TypeScript and the
//! `@nestjs/*` type declarations the fixtures import).

use std::{path::PathBuf, process::Command};

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn nest_ultrafast(args: &[&str]) -> (bool, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_nest-ultrafast"))
        .args(args)
        .output()
        .expect("run nest-ultrafast");
    (
        output.status.success(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

#[test]
fn unsupported_constructs_fail_the_build_with_every_location() {
    let app = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/unsupported");
    let (success, _, stderr) = nest_ultrafast(&["build", "--app", app.to_str().unwrap()]);
    assert!(!success, "{stderr}");

    let expected = [
        ("NU0006", "src/main.ts:6:3"),              // app.enableCors()
        ("NU0005", "src/app.module.ts:7:3"),        // providers
        ("NU0007", "src/cats.controller.ts:6:15"),  // constructor injection
        ("NU0004", "src/cats.controller.ts:10:12"), // this.cats.findAll()
        ("NU0002", "src/cats.controller.ts:13:8"),  // ':id'
        ("NU0003", "src/cats.controller.ts:14:11"), // @Param
        ("NU0001", "src/cats.controller.ts:19:3"),  // @HttpCode
        ("NU0004", "src/cats.controller.ts:21:12"), // template literal
    ];
    for (code, location) in expected {
        assert!(
            stderr.contains(&format!("error[{code}]"))
                && stderr.contains(&format!("--> {location}")),
            "missing {code} at {location} in:\n{stderr}"
        );
    }
    assert!(stderr.contains("(8 errors)"), "{stderr}");
    assert!(
        stderr.contains(
            "error[NU0003]: route handler parameters are not supported yet\n  \
             --> src/cats.controller.ts:14:11\n   = help: "
        ),
        "{stderr}"
    );
}

#[test]
fn emit_prints_ir_and_generated_rust() {
    let app = repo().join("difftest/apps/hello-world");
    let (success, stdout, stderr) =
        nest_ultrafast(&["build", "--emit", "--app", app.to_str().unwrap()]);
    assert!(success, "{stderr}");
    assert!(stdout.contains("\"irVersion\":1"), "{stdout}");
    assert!(
        stdout.contains("fn get_hello(&self) -> Reply {"),
        "{stdout}"
    );
    assert!(
        stdout.contains("Route::new(Method::Post, \"/items\", 201,"),
        "{stdout}"
    );
}
