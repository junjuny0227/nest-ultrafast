//! Runs the TypeScript frontend (`node frontend/index.mjs --app <dir>`).
//!
//! Protocol: the frontend prints one JSON document on stdout, either
//! `{"ok":true,"ir":{…}}` (exit 0) or `{"ok":false,"diagnostics":[…]}` (exit 1).
//! Anything else is a frontend crash, reported with its stderr.
//!
//! Node runs with a larger heap than its default ([`node_options`]): type-checking a large
//! application holds the whole program in memory, and Node's default limit (about 4 GB on a
//! 32 GB machine, less on smaller ones) is not enough for some (twenty, ~870k lines of
//! TypeScript, peaks at 5.9 GB resident).

use std::{ffi::OsString, path::Path, process::Command};

use anyhow::{Context, Result, bail};
use serde::Deserialize;

use crate::{diagnostics::Diagnostic, paths};

/// Node's old-generation heap limit for the frontend, in MB, unless NEST_ULTRAFAST_NODE_OPTIONS
/// or NODE_OPTIONS chooses one. A limit, not a reservation: a small application uses what it
/// needs. Fixed rather than sized from the machine: past physical memory the system swaps,
/// which is slower than an out-of-memory abort but still finishes.
pub const HEAP_MB: u32 = 16384;

/// What `build --help` and `check --help` say about the frontend's Node.
pub const ENVIRONMENT_HELP: &str = "\
Environment:
  NEST_ULTRAFAST_NODE_OPTIONS  Node options for the TypeScript frontend, separated by
                               whitespace; they replace the default heap limit
                               (--max-old-space-size=16384, in MB). Set it empty for
                               Node's own default.
  NODE_OPTIONS                 Read by Node as usual; when it sets --max-old-space-size,
                               nest-ultrafast does not set its own.";

/// The Node options the frontend runs with: NEST_ULTRAFAST_NODE_OPTIONS if set; else none
/// when NODE_OPTIONS already sets the heap limit (a command-line flag would override it);
/// else `--max-old-space-size=`[`HEAP_MB`].
fn node_options(own: Option<OsString>, node_options: Option<OsString>) -> Vec<OsString> {
    if let Some(own) = own {
        return own
            .to_string_lossy()
            .split_whitespace()
            .map(OsString::from)
            .collect();
    }
    let sets_heap = node_options.is_some_and(|value| {
        let value = value.to_string_lossy().replace('_', "-");
        value.contains("--max-old-space-size")
    });
    if sets_heap {
        Vec::new()
    } else {
        vec![format!("--max-old-space-size={HEAP_MB}").into()]
    }
}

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
        .args(node_options(
            std::env::var_os("NEST_ULTRAFAST_NODE_OPTIONS"),
            std::env::var_os("NODE_OPTIONS"),
        ))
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
