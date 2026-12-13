//! Locations of the checkout's own parts (frontend script, runtime crate).
//!
//! nest-ultrafast is installed from a checkout for now, so they are found relative to this
//! crate's source directory. `NEST_ULTRAFAST_FRONTEND` / `NEST_ULTRAFAST_RUNTIME` /
//! `NEST_ULTRAFAST_ENGINE` override them.

use std::{ffi::OsString, path::PathBuf};

use anyhow::{Context, Result, anyhow};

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
    find_engine(
        std::env::var_os("NEST_ULTRAFAST_ENGINE"),
        PathBuf::from(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../target/release/nest-ultrafast-engine"
        ))
        .with_extension(std::env::consts::EXE_EXTENSION),
    )
}

/// The engine `variable` (NEST_ULTRAFAST_ENGINE) names, or else the one at `default`; when
/// there is none, the error says how to get one.
fn find_engine(variable: Option<OsString>, default: PathBuf) -> Result<PathBuf> {
    let how = if variable.is_some() {
        "NEST_ULTRAFAST_ENGINE names no file; point it at an engine binary or unset it"
    } else {
        "build it with `cargo build --release -p nest-ultrafast-engine`, or set \
         NEST_ULTRAFAST_ENGINE to an engine binary"
    };
    let path = variable.map_or(default, PathBuf::from);
    path.canonicalize().map_err(|_| {
        anyhow!(
            "cannot find the nest-ultrafast engine at {}: {how} (or build with `--native`, \
             which compiles the application with cargo instead)",
            path.display()
        )
    })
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
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_engine_says_how_to_build_one() {
        let missing = PathBuf::from("/nest-ultrafast/no/target/release/nest-ultrafast-engine");
        let error = find_engine(None, missing.clone()).unwrap_err().to_string();
        assert_eq!(
            error,
            format!(
                "cannot find the nest-ultrafast engine at {}: build it with `cargo build \
                 --release -p nest-ultrafast-engine`, or set NEST_ULTRAFAST_ENGINE to an engine \
                 binary (or build with `--native`, which compiles the application with cargo \
                 instead)",
                missing.display()
            )
        );
    }

    #[test]
    fn a_variable_naming_no_file_is_not_replaced_by_the_default() {
        let error = find_engine(Some("/no/engine".into()), std::env::current_exe().unwrap())
            .unwrap_err()
            .to_string();
        assert!(
            error.starts_with(
                "cannot find the nest-ultrafast engine at /no/engine: NEST_ULTRAFAST_ENGINE \
                 names no file"
            ),
            "{error}"
        );
    }
}
