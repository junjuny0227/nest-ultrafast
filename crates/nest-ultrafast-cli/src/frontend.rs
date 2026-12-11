//! Runs the TypeScript frontend (`node frontend/index.mjs --app <dir>`).
//!
//! Protocol: the frontend prints one JSON document on stdout, either
//! `{"ok":true,"ir":{…}}` (exit 0) or `{"ok":false,"diagnostics":[…]}` (exit 1).
//! Anything else is a frontend crash, reported with its stderr.

use std::{path::Path, process::Command};

use anyhow::{Context, Result, bail};
use serde::Deserialize;

use crate::{diagnostics::Diagnostic, paths};

pub enum Outcome {
    /// The IR as JSON text, passed on to the translator unchanged.
    Ir(String),
    Unsupported(Vec<Diagnostic>),
}

#[derive(Deserialize)]
struct Reply {
    ok: bool,
    #[serde(default)]
    ir: Option<serde_json::Value>,
    #[serde(default)]
    diagnostics: Vec<Diagnostic>,
}

pub fn run(app: &Path) -> Result<Outcome> {
    let script = paths::frontend_script()?;
    let output = Command::new("node")
        .arg(&script)
        .arg("--app")
        .arg(app)
        .output()
        .context("cannot run `node`; nest-ultrafast needs Node.js to read TypeScript")?;

    let reply: Reply = match serde_json::from_slice(&output.stdout) {
        Ok(reply) => reply,
        Err(_) => bail!(
            "the TypeScript frontend failed ({}):\n{}",
            output.status,
            String::from_utf8_lossy(&output.stderr).trim_end()
        ),
    };
    match (reply.ok, reply.ir) {
        (true, Some(ir)) => Ok(Outcome::Ir(ir.to_string())),
        (false, _) if !reply.diagnostics.is_empty() => Ok(Outcome::Unsupported(reply.diagnostics)),
        _ => bail!("the TypeScript frontend replied without IR or diagnostics"),
    }
}
