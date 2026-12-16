//! The version policy follows a package's dependencies where Node loads them from: the
//! package's real path. pnpm installs `node_modules/<name>` as a link to
//! `node_modules/.pnpm/<name>@<version>/node_modules/<name>`, and that package's own
//! dependencies are its siblings there, not in `node_modules/`.
//!
//! Each test writes such a layout for passport-local (which loads `passport-strategy`)
//! into its own directory under the test target directory; everything else resolves from
//! the repository's `node_modules`, which holds a supported `passport-strategy` 1.0.0.
//!
//! Like `build.rs`, these need Node.js and `npm install` at the repository root.
#![cfg(unix)]

use std::{
    path::{Path, PathBuf},
    process::Command,
};

const TSCONFIG: &str = include_str!("fixtures/unsupported-passport/tsconfig.json");
const MAIN: &str = include_str!("fixtures/unsupported-passport/src/main.ts");
const MODULE: &str = "import { Injectable, Module } from '@nestjs/common';
import { PassportModule, PassportStrategy } from '@nestjs/passport';
import { Strategy } from 'passport-local';

@Injectable()
export class LocalStrategy extends PassportStrategy(Strategy) {
  validate(username: string, password: string) {
    return username === password ? { username } : false;
  }
}

@Module({ imports: [PassportModule], providers: [LocalStrategy] })
export class AppModule {}
";

fn write(path: &Path, contents: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, contents).unwrap();
}

fn package(dir: &Path, name: &str, version: &str) {
    write(
        &dir.join("package.json"),
        &format!(r#"{{ "name": "{name}", "version": "{version}" }}"#),
    );
}

fn link(target: &str, at: &Path) {
    std::fs::create_dir_all(at.parent().unwrap()).unwrap();
    std::os::unix::fs::symlink(target, at).unwrap();
}

/// An app whose passport-local 1.0.0 is installed the pnpm way, with
/// `passport-strategy` `beside` as its sibling in the store (what Node loads) and,
/// when given, `hoisted` at the app's own `node_modules/` (what a walk from the link
/// finds first).
fn pnpm_app(name: &str, beside: &str, hoisted: Option<&str>) -> PathBuf {
    let app = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&app);
    write(&app.join("tsconfig.json"), TSCONFIG);
    write(&app.join("src/main.ts"), MAIN);
    write(&app.join("src/app.module.ts"), MODULE);
    let modules = app.join("node_modules");
    let store = modules.join(".pnpm");
    package(
        &store.join("passport-local@1.0.0/node_modules/passport-local"),
        "passport-local",
        "1.0.0",
    );
    package(
        &store.join(format!(
            "passport-strategy@{beside}/node_modules/passport-strategy"
        )),
        "passport-strategy",
        beside,
    );
    link(
        &format!("../../passport-strategy@{beside}/node_modules/passport-strategy"),
        &store.join("passport-local@1.0.0/node_modules/passport-strategy"),
    );
    link(
        ".pnpm/passport-local@1.0.0/node_modules/passport-local",
        &modules.join("passport-local"),
    );
    if let Some(version) = hoisted {
        package(
            &modules.join("passport-strategy"),
            "passport-strategy",
            version,
        );
    }
    app
}

/// Exit code and stderr of `nest-ultrafast check --app <app>`.
fn check(app: &Path) -> (Option<i32>, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_nest-ultrafast"))
        .args(["check", "--app", app.to_str().unwrap()])
        .env_remove("NEST_ULTRAFAST_FRONTEND")
        .output()
        .expect("run nest-ultrafast");
    (
        output.status.code(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

/// The `passport-strategy` next to passport-local's real path is the one checked: an
/// unsupported one there fails, although the walk from the link would reach the
/// repository's supported 1.0.0.
#[test]
fn a_dependency_beside_the_real_path_is_the_one_checked() {
    let app = pnpm_app("pnpm-strategy-0.9.0", "0.9.0", None);
    let (code, stderr) = check(&app);
    assert_eq!(code, Some(1), "{stderr}");
    assert!(
        stderr.contains(
            "error[NU0010]: passport-local runs passport-strategy 0.9.0, which nest-ultrafast \
             does not reproduce: it supports passport-strategy >=1.0.0 <2.0.0\n  --> src/app.module.ts:6:53"
        ),
        "{stderr}"
    );
    assert!(stderr.contains("(1 error)"), "{stderr}");
}

/// The other way round: a supported `passport-strategy` beside the real path passes,
/// although the app's own `node_modules/` holds an unsupported one that Node never
/// loads for passport-local.
#[test]
fn a_hoisted_copy_node_does_not_load_is_not_checked() {
    let app = pnpm_app("pnpm-strategy-hoisted", "1.0.0", Some("0.9.0"));
    let (code, stderr) = check(&app);
    assert_eq!(code, Some(0), "{stderr}");
    assert!(stderr.contains("is supported"), "{stderr}");
}
