//! Rendering frontend diagnostics in the style of rustc.

use std::fmt::Write;

use serde::Deserialize;

/// One reason the application cannot be translated (see `docs/diagnostics.md`).
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Diagnostic {
    pub code: String,
    pub message: String,
    pub file: String,
    pub line: u32,
    pub column: u32,
    #[serde(default)]
    pub help: Option<String>,
}

pub fn render(diagnostic: &Diagnostic) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "error[{}]: {}", diagnostic.code, diagnostic.message);
    let _ = writeln!(
        out,
        "  --> {}:{}:{}",
        diagnostic.file, diagnostic.line, diagnostic.column
    );
    if let Some(help) = &diagnostic.help {
        let _ = writeln!(out, "   = help: {help}");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_code_location_and_help() {
        let diagnostic = Diagnostic {
            code: "NU0003".into(),
            message: "route handler parameters are not supported yet".into(),
            file: "src/cats.controller.ts".into(),
            line: 7,
            column: 11,
            help: Some("remove the parameter".into()),
        };
        assert_eq!(
            render(&diagnostic),
            "error[NU0003]: route handler parameters are not supported yet\n  \
             --> src/cats.controller.ts:7:11\n   = help: remove the parameter\n"
        );
    }
}
