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
    // The summary line, then the prefilled issue links (`issue_links` below).
    let (diagnostics, links) = stderr.split_once(NOTE).expect("issue links");
    assert!(diagnostics.ends_with("(9 errors)\n"), "{stderr}");
    assert_eq!(links.matches(FORM).count(), 3, "{stderr}");
    assert!(
        links.ends_with(
            "  6 more distinct diagnostics: add the output of `npx nest-ultrafast check --json` \
             to the issue\n"
        ),
        "{stderr}"
    );
}

/// How the note before the issue links starts, and the form they open.
const NOTE: &str = "note: report what nest-ultrafast does not support yet in one click";
const FORM: &str =
    "https://github.com/junjuny0227/nest-ultrafast/issues/new?template=unsupported.yml&";

/// A link's query, decoded as GitHub reads it: every byte outside `A-Za-z0-9-._~` must
/// be percent-encoded.
fn query(link: &str) -> Vec<(String, String)> {
    link.strip_prefix(FORM)
        .expect("a link to the form")
        .split('&')
        .map(|pair| {
            let (key, value) = pair.split_once('=').expect("key=value");
            let mut bytes = Vec::new();
            let mut raw = value.bytes();
            while let Some(byte) = raw.next() {
                if byte == b'%' {
                    let hex = [raw.next().unwrap(), raw.next().unwrap()];
                    bytes.push(u8::from_str_radix(std::str::from_utf8(&hex).unwrap(), 16).unwrap());
                } else {
                    assert!(
                        byte.is_ascii_alphanumeric() || b"-._~".contains(&byte),
                        "unencoded {:?} in {link}",
                        char::from(byte)
                    );
                    bytes.push(byte);
                }
            }
            (key.to_owned(), String::from_utf8(bytes).unwrap())
        })
        .collect()
}

fn installed(package: &str) -> String {
    let manifest = repo()
        .join("node_modules")
        .join(package)
        .join("package.json");
    let manifest: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(manifest).unwrap()).unwrap();
    manifest["version"].as_str().unwrap().to_owned()
}

#[test]
fn issue_links() {
    // One unsupported package call, with CRLF line ends and a U+2028 in a comment: the
    // link's source line must be the line the location counts, as TypeScript counts.
    let app = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("check-issue-link");
    let _ = std::fs::remove_dir_all(&app);
    let packages = PathBuf::from(fixture("unsupported-packages"));
    copy_dir(&packages.join("src"), &app.join("src"));
    std::fs::copy(packages.join("tsconfig.json"), app.join("tsconfig.json")).unwrap();
    let module = [
        "import { Module } from '@nestjs/common';",
        "import { ServeStaticModule } from '@nestjs/serve-static';",
        "/* one line\u{2028}and the next one, for TypeScript */",
        "@Module({",
        "  imports: [",
        "    ServeStaticModule.forRootAsync({ useFactory: () => [] }),",
        "  ],",
        "})",
        "export class AppModule {}",
        "",
    ]
    .join("\r\n");
    std::fs::write(app.join("src/app.module.ts"), module).unwrap();

    let (code, _, stderr) = nest_ultrafast(&["check", "--app", app.to_str().unwrap()], None);
    assert_eq!(code, Some(1), "{stderr}");
    assert!(
        stderr.starts_with(
            "error[NU0010]: `ServeStaticModule.forRootAsync()` of @nestjs/serve-static is not \
             supported yet\n  --> src/app.module.ts:7:5\n"
        ),
        "{stderr}"
    );
    let (_, links) = stderr.split_once(NOTE).expect("issue links");
    let lines: Vec<&str> = links.lines().collect();
    assert_eq!(lines.len(), 2, "one link: {stderr}");
    let link = lines[1]
        .strip_prefix("  NU0010 src/app.module.ts:7:5: ")
        .expect("code and location before the link");
    assert!(link.len() <= 8_000, "{}", link.len());
    let fields = query(link);
    let get = |key: &str| {
        fields
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
            .unwrap_or_else(|| panic!("no {key} in {link}"))
    };
    assert_eq!(get("code"), "NU0010");
    assert_eq!(get("location"), "src/app.module.ts:7:5");
    assert_eq!(
        get("message"),
        "`ServeStaticModule.forRootAsync()` of @nestjs/serve-static is not supported yet"
    );
    assert_eq!(
        get("title"),
        "NU0010: `ServeStaticModule.forRootAsync()` of @nestjs/serve-static is not supported yet"
    );
    assert_eq!(
        get("package"),
        format!("@nestjs/serve-static {}", installed("@nestjs/serve-static"))
    );
    assert_eq!(
        get("snippet"),
        "ServeStaticModule.forRootAsync({ useFactory: () => [] }),"
    );
    let environment = get("environment");
    for line in [
        format!("nest-ultrafast: {}\n", env!("CARGO_PKG_VERSION")),
        format!("@nestjs/core: {}\n", installed("@nestjs/core")),
        "Node.js: v".to_owned(),
        format!("OS: {} {}", std::env::consts::OS, std::env::consts::ARCH),
    ] {
        assert!(environment.contains(&line), "{line} in {environment}");
    }

    // `build` prints the same; `--json` prints no link.
    let (_, _, build_err) = nest_ultrafast(&["build", "--app", app.to_str().unwrap()], None);
    assert_eq!(build_err, stderr);
    let (_, document) = check_json(app.to_str().unwrap(), None);
    assert!(!document.to_string().contains("issues/new"), "{document}");

    // A wiring error, which real Nest reports at startup word for word, gets none.
    let (_, _, stderr) = nest_ultrafast(
        &["check", "--app", &fixture("wiring/missing-provider")],
        None,
    );
    assert!(stderr.contains("error[NU0009]"), "{stderr}");
    assert!(!stderr.contains("issues/new"), "{stderr}");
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
        // After the summary line, one issue link per distinct diagnostic that is not
        // NU0000 or NU0009 (at most 3).
        let (rest, links) = rest.split_once(NOTE).unwrap_or((rest, ""));
        assert!(
            rest.ends_with(&format!("({n} error{})\n", if n == 1 { "" } else { "s" })),
            "{name}: {text}"
        );
        let mut distinct: Vec<(&str, &str)> = items
            .iter()
            .map(|d| (d["code"].as_str().unwrap(), d["message"].as_str().unwrap()))
            .filter(|(code, _)| !["NU0000", "NU0009"].contains(code))
            .collect();
        distinct.dedup();
        distinct.sort_unstable();
        distinct.dedup();
        assert_eq!(
            links.matches(FORM).count(),
            distinct.len().min(3),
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
