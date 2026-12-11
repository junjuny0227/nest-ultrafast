//! Locations of the checkout's own parts (frontend script, runtime crate).
//!
//! nest-ultrafast is installed from a checkout for now, so both are found relative to this
//! crate's source directory. `NEST_ULTRAFAST_FRONTEND` / `NEST_ULTRAFAST_RUNTIME` override them.

use std::path::PathBuf;

use anyhow::{Context, Result};

pub fn frontend_script() -> Result<PathBuf> {
    locate(
        "NEST_ULTRAFAST_FRONTEND",
        concat!(env!("CARGO_MANIFEST_DIR"), "/../../frontend/index.mjs"),
    )
}

pub fn runtime_crate() -> Result<PathBuf> {
    locate(
        "NEST_ULTRAFAST_RUNTIME",
        concat!(env!("CARGO_MANIFEST_DIR"), "/../nest-ultrafast-runtime"),
    )
}

fn locate(variable: &str, default: &str) -> Result<PathBuf> {
    let path = std::env::var_os(variable).map_or_else(|| PathBuf::from(default), PathBuf::from);
    path.canonicalize().with_context(|| {
        format!(
            "cannot find {} (set {variable} to override)",
            path.display()
        )
    })
}
