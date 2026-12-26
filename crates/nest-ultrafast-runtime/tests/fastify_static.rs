//! The parts of @fastify/send that the static files of the Fastify adapter port (M23),
//! checked against the installed package in a Node.js process
//! (tests/fastify/static_oracle.mjs): `Range` headers and content types.
//!
//! Needs `node` on PATH and `npm install` at the repository root.
//! `NEST_ULTRAFAST_FASTIFY_DIR` names another directory whose `node_modules` to compare
//! with.

use std::{path::PathBuf, process::Command};

use nest_ultrafast_runtime::fastify::{files::parse_bytes_range, mime::content_type};
use serde_json::{Value as Json, json};

#[test]
fn ranges_and_types_are_those_of_the_installed_package() {
    let here = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let dir =
        std::env::var_os("NEST_ULTRAFAST_FASTIFY_DIR").map_or(here.join("../.."), PathBuf::from);
    let output = Command::new("node")
        .arg(here.join("tests/fastify/static_oracle.mjs"))
        .arg(dir)
        .output()
        .expect("run node");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let oracle: Json = serde_json::from_slice(&output.stdout).unwrap();
    let mut wrong = Vec::new();

    let ranges = oracle["ranges"].as_array().unwrap();
    for row in ranges {
        let ours = json!(parse_bytes_range(
            row[0].as_u64().unwrap(),
            row[1].as_str().unwrap()
        ));
        if ours != row[2] {
            wrong.push(format!("{row}\n  ours: {ours}"));
        }
    }
    let types = oracle["types"].as_array().unwrap();
    for row in types {
        let ours = content_type(row[0].as_str().unwrap());
        if row[1] != ours {
            wrong.push(format!("{row}\n  ours: {ours}"));
        }
    }

    assert_eq!(ranges.len(), 20_000);
    assert!(types.len() > 8 * 1_200, "{} types", types.len());
    assert!(
        wrong.is_empty(),
        "{} differences:\n{}",
        wrong.len(),
        wrong[..wrong.len().min(12)].join("\n")
    );
}
