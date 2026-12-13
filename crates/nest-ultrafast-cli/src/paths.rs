//! Locations of the checkout's own parts (frontend script, runtime crate).
//!
//! nest-ultrafast is installed from a checkout for now, so they are found relative to this
//! crate's source directory. `NEST_ULTRAFAST_FRONTEND` / `NEST_ULTRAFAST_RUNTIME` /
//! `NEST_ULTRAFAST_ENGINE` override them.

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

/// The prebuilt engine: the workspace's release build of `nest-ultrafast-engine`.
pub fn engine_binary() -> Result<PathBuf> {
    let default = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../target/release/nest-ultrafast-engine"
    );
    locate(
        "NEST_ULTRAFAST_ENGINE",
        &format!("{default}{}", std::env::consts::EXE_SUFFIX),
    )
    .context("the engine is built with `cargo build --release -p nest-ultrafast-engine`")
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
