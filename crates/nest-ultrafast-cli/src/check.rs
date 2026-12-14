//! `nest-ultrafast check`: everything `build` does before it writes anything (the
//! frontend, the wiring check, the lowering both backends share and the Rust the native
//! backend would print), reported without building: no engine, no cargo, no `dist/`.
//!
//! Exit status: 0 supported, 1 unsupported (the same located diagnostics a build
//! prints), 2 a usage or environment error (no application, no Node.js, no frontend).

use std::{path::Path, process::ExitCode};

use anyhow::Result;

use crate::build::{self, Analysis};

/// The application is supported.
const SUPPORTED: u8 = 0;
/// The application has diagnostics.
const UNSUPPORTED: u8 = 1;
/// nest-ultrafast could not look at the application.
const ENVIRONMENT: u8 = 2;

pub fn run(app: &Path) -> ExitCode {
    match check(app) {
        Ok(code) => ExitCode::from(code),
        Err(error) => {
            eprintln!("error: {error:#}");
            ExitCode::from(ENVIRONMENT)
        }
    }
}

fn check(app: &Path) -> Result<u8> {
    let app = build::app_root(app)?;
    let (program, lowered) = match build::analyze(&app)? {
        Analysis::Supported(supported) => (supported.program, supported.lowered),
        Analysis::Unsupported(found) => {
            // Word for word what `build` prints.
            build::report(&app, &found);
            return Ok(UNSUPPORTED);
        }
    };
    // What `--native` would compile; it reports no diagnostics, only its own bugs.
    nest_ultrafast_translate::generate(&lowered).map_err(anyhow::Error::msg)?;

    let count = |n: usize, what: &str| format!("{n} {what}{}", if n == 1 { "" } else { "s" });
    let mut summary = [
        count(program.modules.len(), "module"),
        count(program.controllers.len(), "controller"),
        count(program.providers.len(), "provider"),
        count(lowered.routes.len(), "route"),
    ]
    .join(", ");
    if !lowered.packages.is_empty() {
        let packages: Vec<&str> = lowered
            .packages
            .iter()
            .map(|package| package.specifier.as_str())
            .collect();
        summary.push_str(&format!("; packages: {}", packages.join(", ")));
    }
    eprintln!(
        "nest-ultrafast: {} is supported ({summary}); `nest-ultrafast build` builds it",
        app.display()
    );
    Ok(SUPPORTED)
}
