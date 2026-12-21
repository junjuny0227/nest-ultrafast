//! The "report this" links a failing `check` or `build` prints after its diagnostics: one
//! prefilled GitHub issue form (`.github/ISSUE_TEMPLATE/unsupported.yml`) per kind of
//! problem nest-ultrafast does not support yet, so a user can file it in one click.
//!
//! GitHub fills an issue form's fields from query parameters named after the field ids:
//! `code`, `location`, `message`, `package`, `snippet` and `environment` here, plus the
//! issue's `title`. The form's ids and [`url`]'s keys must stay the same.
//!
//! Which diagnostics get a link: every code except `NU0000` (a TypeScript error, which
//! `tsc` and so `nest build` report too) and `NU0009` (wiring that real Nest refuses at
//! startup with the same message): both are the application's to fix, not gaps of
//! nest-ultrafast. How many: one per distinct code and message (the same refusal at 40
//! call sites is one report), at most [`MAX_LINKS`] in the order printed, then one line
//! that counts the rest and points at `check --json`, which holds them all. A large
//! application has hundreds of diagnostics; a link each would bury the diagnostics.
//!
//! Prefilled: the code, `file:line:column`, the message, the package and its installed
//! version when the message names a package (never guessed from the location), the
//! offending source line read from the application's file (one line, trimmed), and the
//! versions of nest-ultrafast, `@nestjs/core` and Node.js with the operating system.
//! The link only opens the form: nothing is sent until the user submits it.

use std::{collections::HashSet, path::Path, process::Command};

use crate::diagnostics::Diagnostic;

/// The issue form, with the query parameter that chooses it.
const FORM: &str =
    "https://github.com/junjuny0227/nest-ultrafast/issues/new?template=unsupported.yml";

/// The longest link printed, in bytes. GitHub answers 414 above about 8 KB of URL; the
/// source line is cut to fit (it is the only field that can be arbitrarily long).
pub const URL_LIMIT: usize = 8_000;

/// Links printed at most; the rest are counted.
pub const MAX_LINKS: usize = 3;

/// The issue title is `<code>: <message>`, cut to this many characters.
const TITLE_CHARS: usize = 100;

/// What a cut field ends with: `…`, percent-encoded.
const ELLIPSIS: &str = "%E2%80%A6";

/// Whether a diagnostic with this code is something to report to nest-ultrafast.
pub fn reportable(code: &str) -> bool {
    !matches!(code, "NU0000" | "NU0009")
}

/// The versions the form's Environment field asks for.
pub struct Environment {
    pub nest_ultrafast: String,
    pub nest_core: Option<String>,
    pub node: Option<String>,
    pub os: String,
}

impl Environment {
    /// This CLI's version, the `@nestjs/core` the application resolves, `node --version`
    /// (the Node.js the frontend ran on) and the platform.
    pub fn detect(app: &Path) -> Environment {
        let node = Command::new("node")
            .arg("--version")
            .output()
            .ok()
            .filter(|output| output.status.success())
            .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_owned())
            .filter(|version| !version.is_empty());
        Environment {
            nest_ultrafast: env!("CARGO_PKG_VERSION").to_owned(),
            nest_core: installed_version(app, "@nestjs/core"),
            node,
            os: format!("{} {}", std::env::consts::OS, std::env::consts::ARCH),
        }
    }

    /// The field's text, in the form's own layout; what is unknown is left blank.
    fn text(&self) -> String {
        format!(
            "nest-ultrafast: {}\n@nestjs/core: {}\nNode.js: {}\nOS: {}",
            self.nest_ultrafast,
            self.nest_core.as_deref().unwrap_or(""),
            self.node.as_deref().unwrap_or(""),
            self.os
        )
    }
}

/// The lines printed after the summary line: a note, up to [`MAX_LINKS`] links and a count
/// of the rest. Empty when no diagnostic is reportable.
pub fn render(app: &Path, found: &[Diagnostic]) -> String {
    render_with(app, found, || Environment::detect(app))
}

fn render_with(
    app: &Path,
    found: &[Diagnostic],
    environment: impl FnOnce() -> Environment,
) -> String {
    let mut seen = HashSet::new();
    let distinct: Vec<&Diagnostic> = found
        .iter()
        .filter(|d| reportable(&d.code) && seen.insert((d.code.as_str(), d.message.as_str())))
        .collect();
    if distinct.is_empty() {
        return String::new();
    }
    let environment = environment().text();
    let mut out = String::from(
        "note: report what nest-ultrafast does not support yet in one click: each link opens a \
         prefilled issue form with the diagnostic and its source line (review it before you \
         submit)\n",
    );
    for diagnostic in distinct.iter().take(MAX_LINKS) {
        out.push_str(&format!(
            "  {} {}:{}:{}: {}\n",
            diagnostic.code,
            diagnostic.file,
            diagnostic.line,
            diagnostic.column,
            link(app, diagnostic, &environment)
        ));
    }
    if distinct.len() > MAX_LINKS {
        let more = distinct.len() - MAX_LINKS;
        out.push_str(&format!(
            "  {more} more distinct diagnostic{}: add the output of `npx nest-ultrafast check \
             --json` to the issue\n",
            if more == 1 { "" } else { "s" }
        ));
    }
    out
}

/// The form's fields as the link fills them in.
pub struct Fields<'a> {
    pub code: &'a str,
    pub location: &'a str,
    pub message: &'a str,
    pub package: Option<&'a str>,
    pub snippet: Option<&'a str>,
    pub environment: &'a str,
}

fn link(app: &Path, diagnostic: &Diagnostic, environment: &str) -> String {
    let location = format!(
        "{}:{}:{}",
        diagnostic.file, diagnostic.line, diagnostic.column
    );
    let package = named_package(&diagnostic.message).map(|(name, version)| {
        match version.or_else(|| installed_version(app, &name)) {
            Some(version) => format!("{name} {version}"),
            None => name,
        }
    });
    let snippet = source_line(app, &diagnostic.file, diagnostic.line);
    url(&Fields {
        code: &diagnostic.code,
        location: &location,
        message: &diagnostic.message,
        package: package.as_deref(),
        snippet: snippet.as_deref(),
        environment,
    })
}

/// The form's URL with every field percent-encoded, at most [`URL_LIMIT`] bytes: the
/// fields that identify the problem whole, then the title, then as much of the source line
/// as fits (cut with `…`).
pub fn url(fields: &Fields) -> String {
    let mut out = String::from(FORM);
    for (key, value) in [
        ("code", Some(fields.code)),
        ("location", Some(fields.location)),
        ("package", fields.package),
        ("environment", Some(fields.environment)),
    ] {
        if let Some(value) = value {
            push(&mut out, key, value, usize::MAX);
        }
    }
    // A message too long for the link (none is near) is cut, leaving room for the rest.
    let reserve = "&title=".len() + "&snippet=".len() + 3 * ELLIPSIS.len() + 64;
    push(
        &mut out,
        "message",
        fields.message,
        URL_LIMIT.saturating_sub(reserve),
    );
    let first_line = fields.message.lines().next().unwrap_or_default();
    let title = format!("{}: {first_line}", fields.code);
    let title: String = if title.chars().count() > TITLE_CHARS {
        title.chars().take(TITLE_CHARS - 1).chain(['…']).collect()
    } else {
        title
    };
    push(&mut out, "title", &title, URL_LIMIT);
    if let Some(snippet) = fields.snippet.filter(|s| !s.is_empty()) {
        push(&mut out, "snippet", snippet, URL_LIMIT);
    }
    out
}

/// Appends `&key=value`, percent-encoded, while `out` stays within `limit` bytes; a value
/// that does not fit whole is cut at a character and ends with `…`, and one with no room
/// for a character is left out.
fn push(out: &mut String, key: &str, value: &str, limit: usize) {
    let limit = limit.min(URL_LIMIT);
    let start = out.len();
    out.push('&');
    out.push_str(key);
    out.push('=');
    let mut encoded = [0u8; 4];
    let mut chars = value.chars().peekable();
    while let Some(c) = chars.next() {
        let mut piece = String::new();
        for byte in c.encode_utf8(&mut encoded).bytes() {
            if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
                piece.push(char::from(byte));
            } else {
                piece.push_str(&format!("%{byte:02X}"));
            }
        }
        // The last character needs no room for `…` after it.
        let room = if chars.peek().is_some() {
            ELLIPSIS.len()
        } else {
            0
        };
        if out.len() + piece.len() + room > limit {
            if out.len() + ELLIPSIS.len() > limit || out.len() == start + key.len() + 2 {
                out.truncate(start);
            } else {
                out.push_str(ELLIPSIS);
            }
            return;
        }
        out.push_str(&piece);
    }
}

/// Line `line` (1-based) of the application's `file`, trimmed: the line breaks TypeScript
/// counts (`\n`, `\r\n`, `\r`, U+2028, U+2029) are the ones the location counts too.
/// None when the file cannot be read, the line does not exist or holds only whitespace.
fn source_line(app: &Path, file: &str, line: u32) -> Option<String> {
    let bytes = std::fs::read(app.join(file)).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    let found = nth_line(text, line)?.trim();
    (!found.is_empty()).then(|| found.to_owned())
}

fn nth_line(text: &str, line: u32) -> Option<&str> {
    let mut current = 1;
    let mut start = 0;
    let mut chars = text.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        let next = match c {
            '\n' | '\u{2028}' | '\u{2029}' => at + c.len_utf8(),
            '\r' if chars.peek().is_some_and(|&(_, next)| next == '\n') => {
                chars.next();
                at + 2
            }
            '\r' => at + 1,
            _ => continue,
        };
        if current == line {
            return Some(&text[start..at]);
        }
        current += 1;
        start = next;
    }
    (current == line).then(|| &text[start..])
}

/// The npm package a diagnostic's message names, with the version when the message states
/// it: `<pkg> <version> is installed; ...`, `<pkg> runs <dep> <version>, which ...` (the
/// dependency), `... the package <pkg>`, else the first scoped name (`@nestjs/config`).
fn named_package(message: &str) -> Option<(String, Option<String>)> {
    let first = message.lines().next()?;
    if let Some((head, _)) = first.split_once(" is installed; nest-ultrafast supports ") {
        let (name, version) = match head.strip_suffix(" (unknown version)") {
            Some(name) => (name, None),
            None => {
                let (name, version) = head.rsplit_once(' ')?;
                (name, Some(version.to_owned()))
            }
        };
        return is_package_name(name).then(|| (name.to_owned(), version));
    }
    if let Some((head, _)) = first.split_once(", which nest-ultrafast does not reproduce")
        && let Some((_, ran)) = head.split_once(" runs ")
        && let Some((name, version)) = ran.split_once(' ')
        && is_package_name(name)
    {
        let version = (version != "(unknown version)").then(|| version.to_owned());
        return Some((name.to_owned(), version));
    }
    if let Some((_, rest)) = first.split_once("the package ") {
        let name = package_prefix(rest);
        if is_package_name(name) {
            return Some((name.to_owned(), None));
        }
    }
    first
        .char_indices()
        .filter(|&(at, c)| {
            c == '@'
                && first[..at]
                    .chars()
                    .next_back()
                    .is_none_or(|before| matches!(before, ' ' | '`' | '(' | '\'' | '"'))
        })
        .map(|(at, _)| package_prefix(&first[at..]))
        .find(|name| name.contains('/') && is_package_name(name))
        .map(|name| (name.to_owned(), None))
}

/// The longest prefix made of package-name characters, without a trailing `.`.
fn package_prefix(text: &str) -> &str {
    let end = text
        .find(|c: char| !is_package_char(c))
        .unwrap_or(text.len());
    text[..end].trim_end_matches('.')
}

fn is_package_char(c: char) -> bool {
    c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '-' | '.' | '_' | '~' | '@' | '/')
}

/// npm's rules for a (lowercase) package name: `name` or `@scope/name`.
fn is_package_name(name: &str) -> bool {
    let part = |p: &str| {
        !p.is_empty()
            && !p.starts_with('.')
            && !p.starts_with('_')
            && p.chars()
                .all(|c| is_package_char(c) && c != '@' && c != '/')
    };
    match name.strip_prefix('@') {
        Some(scoped) => scoped
            .split_once('/')
            .is_some_and(|(scope, rest)| part(scope) && part(rest)),
        None => part(name),
    }
}

/// The version in `node_modules/<name>/package.json` of the application's directory or the
/// nearest directory above it that has one, as Node resolves a package.
fn installed_version(app: &Path, name: &str) -> Option<String> {
    app.ancestors().find_map(|dir| {
        let text =
            std::fs::read_to_string(dir.join("node_modules").join(name).join("package.json"))
                .ok()?;
        let manifest: serde_json::Value = serde_json::from_str(&text).ok()?;
        manifest["version"].as_str().map(str::to_owned)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The query of a link, decoded, as GitHub reads it.
    fn decode(url: &str) -> Vec<(String, String)> {
        let query = url.strip_prefix(FORM).expect("the form").strip_prefix('&');
        query
            .into_iter()
            .flat_map(|query| query.split('&'))
            .map(|pair| {
                let (key, value) = pair.split_once('=').expect("key=value");
                let mut bytes = Vec::new();
                let mut raw = value.bytes();
                while let Some(byte) = raw.next() {
                    assert!(
                        byte.is_ascii_alphanumeric() || b"-._~%".contains(&byte),
                        "{value}: unencoded {:?}",
                        char::from(byte)
                    );
                    if byte == b'%' {
                        let hex = [raw.next().unwrap(), raw.next().unwrap()];
                        let hex = std::str::from_utf8(&hex).unwrap();
                        bytes.push(u8::from_str_radix(hex, 16).unwrap());
                    } else {
                        bytes.push(byte);
                    }
                }
                (key.to_owned(), String::from_utf8(bytes).expect("UTF-8"))
            })
            .collect()
    }

    fn field<'a>(pairs: &'a [(String, String)], key: &str) -> Option<&'a str> {
        pairs
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }

    fn fields<'a>(snippet: Option<&'a str>) -> Fields<'a> {
        Fields {
            code: "NU0010",
            location: "src/app.module.ts:15:5",
            message: "`ServeStaticModule.forRootAsync()` of @nestjs/serve-static is not supported yet",
            package: Some("@nestjs/serve-static 12.1.1"),
            snippet,
            environment: "nest-ultrafast: 0.11.0\n@nestjs/core: 12.6.2\nNode.js: v26.15.0\nOS: macos aarch64",
        }
    }

    #[test]
    fn every_field_survives_the_round_trip() {
        let snippet = "ServeStaticModule.forRootAsync({ useFactory: () => [{ rootPath: '/a&b=c?d#e%f+g' }] }), // 한국어 ✓";
        let url = url(&fields(Some(snippet)));
        let pairs = decode(&url);
        let keys: Vec<&str> = pairs.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(
            keys,
            [
                "code",
                "location",
                "package",
                "environment",
                "message",
                "title",
                "snippet"
            ]
        );
        assert_eq!(field(&pairs, "code"), Some("NU0010"));
        assert_eq!(field(&pairs, "location"), Some("src/app.module.ts:15:5"));
        assert_eq!(
            field(&pairs, "package"),
            Some("@nestjs/serve-static 12.1.1")
        );
        assert_eq!(
            field(&pairs, "environment"),
            Some(
                "nest-ultrafast: 0.11.0\n@nestjs/core: 12.6.2\nNode.js: v26.15.0\nOS: macos aarch64"
            )
        );
        assert_eq!(
            field(&pairs, "message"),
            Some("`ServeStaticModule.forRootAsync()` of @nestjs/serve-static is not supported yet")
        );
        assert_eq!(
            field(&pairs, "title"),
            Some(
                "NU0010: `ServeStaticModule.forRootAsync()` of @nestjs/serve-static is not supported yet"
            )
        );
        assert_eq!(field(&pairs, "snippet"), Some(snippet));
        assert!(url.contains("&snippet=ServeStaticModule.forRootAsync%28%7B%20useFactory"));
    }

    #[test]
    fn unknown_fields_are_left_out_and_the_title_is_cut() {
        let message = "x".repeat(300);
        let url = url(&Fields {
            message: &message,
            package: None,
            ..fields(None)
        });
        let pairs = decode(&url);
        assert_eq!(field(&pairs, "package"), None);
        assert_eq!(field(&pairs, "snippet"), None);
        assert_eq!(field(&pairs, "message"), Some(message.as_str()));
        let title = field(&pairs, "title").unwrap();
        assert_eq!(title.chars().count(), TITLE_CHARS);
        assert!(
            title.starts_with("NU0010: xxx") && title.ends_with("x…"),
            "{title}"
        );
    }

    #[test]
    fn a_long_source_line_is_cut_to_the_limit() {
        for unit in ["a", "é", "한", "😀", " "] {
            let snippet = unit.repeat(URL_LIMIT * 2);
            let url = url(&fields(Some(&snippet)));
            assert!(url.len() <= URL_LIMIT, "{unit}: {}", url.len());
            assert!(url.len() > URL_LIMIT - 16, "{unit}: {}", url.len());
            let pairs = decode(&url);
            let cut = field(&pairs, "snippet").unwrap();
            assert!(cut.ends_with('…'), "{unit}");
            assert!(snippet.starts_with(cut.trim_end_matches('…')), "{unit}");
            // The fields before it are whole.
            assert_eq!(field(&pairs, "location"), Some("src/app.module.ts:15:5"));
        }
    }

    #[test]
    fn source_lines_are_counted_as_typescript_counts_them() {
        let text = "one\r\ntwo\rthree\nfour\u{2028}five\u{2029}  six  \n";
        let lines: Vec<Option<&str>> = (1..=8).map(|n| nth_line(text, n)).collect();
        assert_eq!(
            lines,
            [
                Some("one"),
                Some("two"),
                Some("three"),
                Some("four"),
                Some("five"),
                Some("  six  "),
                Some(""),
                None
            ]
        );
        assert_eq!(nth_line("only", 1), Some("only"));
        assert_eq!(nth_line("", 1), Some(""));
        assert_eq!(nth_line("a", 0), None);
    }

    #[test]
    fn packages_are_named_only_when_the_message_names_them() {
        /// A message, and the package and version found in it.
        type Case<'a> = (&'a str, Option<(&'a str, Option<&'a str>)>);
        let cases: [Case; 9] = [
            (
                "@nestjs/core 13.0.0 is installed; nest-ultrafast supports >=12.0.0 <13.0.0",
                Some(("@nestjs/core", Some("13.0.0"))),
            ),
            (
                "helmet (unknown version) is installed; nest-ultrafast supports >=8.0.0 <9.0.0",
                Some(("helmet", None)),
            ),
            (
                "@nestjs/common runs class-validator 0.14.1, which nest-ultrafast does not reproduce: it supports class-validator >=0.15.1 <0.16.0",
                Some(("class-validator", Some("0.14.1"))),
            ),
            (
                "`slugify()` is code of the package slugify: calling it is not supported",
                Some(("slugify", None)),
            ),
            (
                "`ServeStaticModule.forRootAsync()` of @nestjs/serve-static is not supported yet",
                Some(("@nestjs/serve-static", None)),
            ),
            (
                "the compiler plugin `@nestjs/graphql` is not supported: with the tsc builder ...",
                Some(("@nestjs/graphql", None)),
            ),
            (
                "`@ApiTags()` takes tag names (strings) here: for an object, @nestjs/swagger reads `name`",
                Some(("@nestjs/swagger", None)),
            ),
            ("`@Next` is not supported yet", None),
            ("this call is not supported yet", None),
        ];
        for (message, expected) in cases {
            let found = named_package(message);
            let found = found
                .as_ref()
                .map(|(name, version)| (name.as_str(), version.as_deref()));
            assert_eq!(found, expected, "{message}");
        }
    }

    fn diagnostic(code: &str, message: &str, line: u32) -> Diagnostic {
        Diagnostic {
            code: code.into(),
            message: message.into(),
            file: "src/app.controller.ts".into(),
            line,
            column: 3,
            help: None,
        }
    }

    fn environment() -> Environment {
        Environment {
            nest_ultrafast: "0.11.0".into(),
            nest_core: None,
            node: Some("v26.15.0".into()),
            os: "macos aarch64".into(),
        }
    }

    #[test]
    fn one_link_per_distinct_diagnostic_up_to_the_limit() {
        let app = Path::new("/no/such/app");
        let found: Vec<Diagnostic> = [
            ("NU0004", "this call is not supported yet", 1),
            ("NU0004", "this call is not supported yet", 2),
            ("NU0003", "`@Next` is not supported yet", 3),
            ("NU0004", "`a` is not supported yet", 4),
            ("NU0007", "setters are not supported yet", 5),
            ("NU0001", "`@Sse` is not supported yet", 6),
        ]
        .into_iter()
        .map(|(code, message, line)| diagnostic(code, message, line))
        .collect();
        let text = render_with(app, &found, environment);
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 1 + MAX_LINKS + 1, "{text}");
        assert!(lines[0].starts_with("note: "), "{text}");
        assert!(lines[1].starts_with("  NU0004 src/app.controller.ts:1:3: https://github.com/junjuny0227/nest-ultrafast/issues/new?template=unsupported.yml&code=NU0004&"));
        assert!(lines[2].starts_with("  NU0003 src/app.controller.ts:3:3: https://"));
        assert!(lines[3].starts_with("  NU0004 src/app.controller.ts:4:3: https://"));
        assert_eq!(
            lines[4],
            "  2 more distinct diagnostics: add the output of `npx nest-ultrafast check --json` to the issue"
        );
        let url = lines[1].split_once(": https://").unwrap().1;
        let pairs = decode(&format!("https://{url}"));
        assert_eq!(
            field(&pairs, "environment"),
            Some("nest-ultrafast: 0.11.0\n@nestjs/core: \nNode.js: v26.15.0\nOS: macos aarch64")
        );
        // No file to read: no snippet, no package named.
        assert_eq!(field(&pairs, "snippet"), None);
        assert_eq!(field(&pairs, "package"), None);
    }

    #[test]
    fn typescript_and_wiring_errors_get_no_link() {
        let app = Path::new("/no/such/app");
        let found = [
            diagnostic(
                "NU0000",
                "TS2322: Type 'string' is not assignable to type 'number'.",
                1,
            ),
            diagnostic(
                "NU0009",
                "Nest can't resolve dependencies of the CatsService (?).",
                2,
            ),
        ];
        let text = render_with(app, &found, || panic!("no environment without a link"));
        assert_eq!(text, "");
        assert!(reportable("NU0010") && reportable("NU0008") && reportable("NU0011"));
    }
}
