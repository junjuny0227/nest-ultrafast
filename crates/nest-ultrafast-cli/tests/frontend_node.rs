//! The Node the TypeScript frontend runs in: a larger heap than Node's default (large
//! applications run out of it while type-checking), NEST_ULTRAFAST_NODE_OPTIONS in its
//! place, and NODE_OPTIONS's own heap limit left alone (`src/frontend.rs`).
//!
//! A stand-in frontend (NEST_ULTRAFAST_FRONTEND) reports the options Node started it with
//! and V8's heap limit as a diagnostic, so these check what Node really received.

use std::{path::PathBuf, process::Command};

/// The stand-in frontend, written once per test (they run in parallel).
fn frontend(name: &str) -> PathBuf {
    let script =
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("node-options-{name}.mjs"));
    std::fs::write(
        &script,
        r#"import v8 from 'node:v8';
const limit = Math.round(v8.getHeapStatistics().heap_size_limit / 2 ** 20);
const message = JSON.stringify({ execArgv: process.execArgv, limit });
process.stdout.write(JSON.stringify({ ok: false, diagnostics: [{ code: 'NU0008', message, file: 'x', line: 1, column: 1 }] }) + '\n');
process.exitCode = 1;
"#,
    )
    .unwrap();
    script
}

/// Node's options and heap limit (MB) for the frontend, with these environment variables.
fn node_of(name: &str, env: &[(&str, &str)]) -> (Vec<String>, u64) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_nest-ultrafast"));
    command
        .args(["check", "--json", "--app", env!("CARGO_TARGET_TMPDIR")])
        .env("NEST_ULTRAFAST_FRONTEND", frontend(name))
        .env_remove("NEST_ULTRAFAST_NODE_OPTIONS")
        .env_remove("NODE_OPTIONS");
    for (key, value) in env {
        command.env(key, value);
    }
    let output = command.output().expect("run nest-ultrafast");
    let document: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap_or_else(|_| {
        panic!(
            "stdout is JSON: {}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        )
    });
    let reported: serde_json::Value =
        serde_json::from_str(document["diagnostics"][0]["message"].as_str().unwrap()).unwrap();
    let exec_argv = reported["execArgv"]
        .as_array()
        .unwrap()
        .iter()
        .map(|arg| arg.as_str().unwrap().to_owned())
        .collect();
    (exec_argv, reported["limit"].as_u64().unwrap())
}

/// By default Node gets `--max-old-space-size=16384`, and V8 takes it (Node's own default
/// is at most about 4 GB).
#[test]
fn the_frontend_runs_with_a_16_gb_heap_limit() {
    let (exec_argv, limit) = node_of("default", &[]);
    assert_eq!(exec_argv, ["--max-old-space-size=16384"]);
    assert!((16384..16384 + 512).contains(&limit), "{limit} MB");
}

/// NEST_ULTRAFAST_NODE_OPTIONS replaces the default, word by word.
#[test]
fn nest_ultrafast_node_options_replace_the_default() {
    let (exec_argv, limit) = node_of(
        "own",
        &[(
            "NEST_ULTRAFAST_NODE_OPTIONS",
            " --max-old-space-size=3000  --stack-size=2000 ",
        )],
    );
    assert_eq!(
        exec_argv,
        ["--max-old-space-size=3000", "--stack-size=2000"]
    );
    assert!((3000..3000 + 512).contains(&limit), "{limit} MB");
}

/// Empty: no options at all, Node's own default heap.
#[test]
fn an_empty_nest_ultrafast_node_options_leaves_nodes_default() {
    let (exec_argv, limit) = node_of("empty", &[("NEST_ULTRAFAST_NODE_OPTIONS", "")]);
    assert!(exec_argv.is_empty(), "{exec_argv:?}");
    assert!(limit < 16384, "{limit} MB");
}

/// NODE_OPTIONS setting the heap limit wins: a command-line flag would override it, so none
/// is passed. NODE_OPTIONS without it gets the default flag beside it.
#[test]
fn node_options_with_a_heap_limit_are_left_alone() {
    let (exec_argv, limit) = node_of(
        "node-options",
        &[("NODE_OPTIONS", "--max-old-space-size=2500")],
    );
    assert!(exec_argv.is_empty(), "{exec_argv:?}");
    assert!((2500..2500 + 512).contains(&limit), "{limit} MB");

    let (exec_argv, limit) = node_of(
        "node-options-other",
        &[("NODE_OPTIONS", "--no-deprecation")],
    );
    assert_eq!(exec_argv, ["--max-old-space-size=16384"]);
    assert!((16384..16384 + 512).contains(&limit), "{limit} MB");
}

/// `check --help` and `build --help` document both variables and the default.
#[test]
fn the_help_documents_the_node_options() {
    for command in ["check", "build"] {
        let output = Command::new(env!("CARGO_BIN_EXE_nest-ultrafast"))
            .args([command, "--help"])
            .output()
            .expect("run nest-ultrafast");
        let help = String::from_utf8_lossy(&output.stdout);
        for needle in [
            "NEST_ULTRAFAST_NODE_OPTIONS",
            "NODE_OPTIONS",
            "--max-old-space-size=16384",
        ] {
            assert!(
                help.contains(needle),
                "{command} --help lacks {needle}:\n{help}"
            );
        }
    }
}
