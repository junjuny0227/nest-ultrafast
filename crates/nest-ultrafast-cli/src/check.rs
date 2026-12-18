//! `nest-ultrafast check`: everything `build` does before it writes anything (the
//! frontend, the wiring check, the lowering both backends share and the Rust the native
//! backend would print), reported without building: no engine, no cargo, no `dist/`.
//!
//! Exit status: 0 supported, 1 unsupported (the same located diagnostics a build
//! prints), 2 a usage or environment error (no application, no Node.js, no frontend).
//!
//! With `--json`, the same outcome is one JSON document on stdout and nothing on
//! stderr (clap's usage errors aside), with the same exit status:
//! `{"status":"supported","modules":…,"controllers":…,"providers":…,"routes":…,"packages":[…]}`,
//! `{"status":"unsupported","stage":"frontend"|"wiring"|"lowering","diagnostics":[…]}`
//! (each `{code,message,file,line,column,help?}`, as `build` prints them) or
//! `{"status":"error","error":"…"}`.

use std::{path::Path, process::ExitCode};

use anyhow::Result;
use serde_json::json;

use crate::build::{self, Analysis};

/// The application is supported.
const SUPPORTED: u8 = 0;
/// The application has diagnostics.
const UNSUPPORTED: u8 = 1;
/// nest-ultrafast could not look at the application.
const ENVIRONMENT: u8 = 2;

pub fn run(app: &Path, json: bool) -> ExitCode {
    let (code, report) = match check(app, json) {
        Ok(found) => found,
        Err(error) => (
            ENVIRONMENT,
            Report {
                text: format!("error: {error:#}\n"),
                json: json!({ "status": "error", "error": format!("{error:#}") }),
            },
        ),
    };
    if json {
        println!("{}", report.json);
    } else {
        eprint!("{}", report.text);
    }
    ExitCode::from(code)
}

/// The outcome both ways: the text `check` prints on stderr, and the JSON document.
struct Report {
    text: String,
    json: serde_json::Value,
}

fn check(app: &Path, json: bool) -> Result<(u8, Report)> {
    let app = build::app_root(app)?;
    let (program, lowered) = match build::analyze(&app)? {
        Analysis::Supported(supported) => (supported.program, supported.lowered),
        Analysis::Unsupported(stage, found) => {
            let report = Report {
                // Word for word what `build` prints. Not made for `--json`, which
                // prints no text (the issue links it holds look up versions).
                text: if json {
                    String::new()
                } else {
                    build::render_report(&app, &found)
                },
                json: json!({ "status": "unsupported", "stage": stage.name(), "diagnostics": found }),
            };
            return Ok((UNSUPPORTED, report));
        }
    };
    // What `--native` would compile; it reports no diagnostics, only its own bugs.
    nest_ultrafast_translate::generate(&lowered).map_err(anyhow::Error::msg)?;

    let packages: Vec<&str> = lowered
        .packages
        .iter()
        .map(|package| package.specifier.as_str())
        .collect();
    let count = |n: usize, what: &str| format!("{n} {what}{}", if n == 1 { "" } else { "s" });
    let mut summary = [
        count(program.modules.len(), "module"),
        count(program.controllers.len(), "controller"),
        count(program.providers.len(), "provider"),
        count(lowered.routes.len(), "route"),
    ]
    .join(", ");
    if !packages.is_empty() {
        summary.push_str(&format!("; packages: {}", packages.join(", ")));
    }
    let report = Report {
        text: format!(
            "nest-ultrafast: {} is supported ({summary}); `nest-ultrafast build` builds it\n",
            app.display()
        ),
        json: json!({
            "status": "supported",
            "modules": program.modules.len(),
            "controllers": program.controllers.len(),
            "providers": program.providers.len(),
            "routes": lowered.routes.len(),
            "packages": packages,
        }),
    };
    Ok((SUPPORTED, report))
}
