//! Rendering frontend diagnostics in the style of rustc.

use std::fmt::Write;

use serde::{Deserialize, Serialize};

/// One reason the application cannot be translated (see `docs/diagnostics.md`).
#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Diagnostic {
    pub code: String,
    pub message: String,
    pub file: String,
    pub line: u32,
    pub column: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub help: Option<String>,
}

impl From<nest_ultrafast_translate::Diagnostic> for Diagnostic {
    fn from(diagnostic: nest_ultrafast_translate::Diagnostic) -> Self {
        Diagnostic {
            code: diagnostic.code.to_owned(),
            message: diagnostic.message,
            file: diagnostic.file,
            line: diagnostic.line,
            column: diagnostic.column,
            help: diagnostic.help,
        }
    }
}

/// `error[CODE]: message`, the location, and `= help:`. A multi-line message is printed
/// as it is (Nest's own messages have several lines); help lines after the first are
/// indented under the first.
pub fn render(diagnostic: &Diagnostic) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "error[{}]: {}", diagnostic.code, diagnostic.message);
    let _ = writeln!(
        out,
        "  --> {}:{}:{}",
        diagnostic.file, diagnostic.line, diagnostic.column
    );
    if let Some(help) = &diagnostic.help {
        let mut lines = help.lines();
        let _ = writeln!(out, "   = help: {}", lines.next().unwrap_or_default());
        for line in lines {
            if line.is_empty() {
                let _ = writeln!(out);
            } else {
                let _ = writeln!(out, "           {line}");
            }
        }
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

    #[test]
    fn indents_multi_line_help() {
        let diagnostic = Diagnostic {
            code: "NU0009".into(),
            message:
                "Nest cannot create the AppModule instance.\nThe module at index [0] is undefined."
                    .into(),
            file: "src/app.module.ts".into(),
            line: 4,
            column: 13,
            help: Some("Potential causes:\n- a cycle\n\nScope []".into()),
        };
        assert_eq!(
            render(&diagnostic),
            "error[NU0009]: Nest cannot create the AppModule instance.\nThe module at index [0] is undefined.\n  \
             --> src/app.module.ts:4:13\n   = help: Potential causes:\n           - a cycle\n\n           Scope []\n"
        );
    }
}
