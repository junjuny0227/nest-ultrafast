//! The closed Handlebars subset: text, comments, `{{path}}`, `{{{path}}}`/`{{&path}}`,
//! `{{#if path}}`, `{{#unless path}}` and `{{#each path}}` with `{{else}}`, `{{^}}` and
//! `{{else if path}}`, `~` whitespace control, and the paths those take (`a.b`, `a/b`,
//! `[any name]`, `this`, `.`, `../x`, `@index`, `@key`, `@first`, `@last`).
//!
//! A port of handlebars 4.7.10's lexer rules, of the grammar's productions for these
//! forms (`compiler/parser.js`, `compiler/helpers.js`) and of `compiler/whitespace-control.js`.
//! Everything else, a syntax error included, is [`Refused`] with its line: the build
//! refuses the same forms where it finds the view (frontend/lib/packages/hbs.mjs, which
//! walks Handlebars' own syntax tree), so this answers for a view changed since.

use crate::js::{JsString, number};

/// What a template has that the subset does not, and its line (1-based).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refused {
    pub line: usize,
    pub what: String,
}

/// `~` on the opening and the closing delimiter.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Strip {
    open: bool,
    close: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Helper {
    If,
    Unless,
    Each,
}

/// A variable of `{{#each}}`'s data frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Data {
    Index,
    Key,
    First,
    Last,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Path {
    /// `../a.b`: `depth` contexts up, then the properties `parts` (none: the context).
    Context { depth: usize, parts: Vec<JsString> },
    /// `@index`
    Data(Data),
}

#[derive(Debug, Clone)]
pub(super) enum Node {
    Content(Content),
    Comment(Strip),
    Mustache {
        path: Path,
        escaped: bool,
        strip: Strip,
    },
    Block(Box<Block>),
}

/// A `ContentStatement`: `original` is what whitespace control tests, `value` what is left.
#[derive(Debug, Clone)]
pub(super) struct Content {
    pub(super) value: String,
    original: String,
    left_stripped: bool,
    right_stripped: bool,
}

#[derive(Debug, Clone)]
pub(super) struct Block {
    pub(super) helper: Helper,
    pub(super) param: Path,
    pub(super) program: Program,
    pub(super) inverse: Option<Program>,
    open_strip: Strip,
    inverse_strip: Strip,
    close_strip: Strip,
}

#[derive(Debug, Clone, Default)]
pub(super) struct Program {
    pub(super) body: Vec<Node>,
    /// The program of an `{{else if}}`: its one statement is that block.
    chained: bool,
    /// `useDepths`: something in it reads a `../`. Only then Handlebars keeps the contexts
    /// above, and compares each new one with the last (which can throw).
    pub(super) depths: bool,
}

impl Program {
    fn mark_depths(&mut self) -> bool {
        let up = |path: &Path| matches!(path, Path::Context { depth: 1.., .. });
        for node in &mut self.body {
            self.depths |= match node {
                Node::Content(_) | Node::Comment(_) => false,
                Node::Mustache { path, .. } => up(path),
                Node::Block(block) => {
                    let inside = block.program.mark_depths();
                    let inverse = block.inverse.as_mut().is_some_and(Program::mark_depths);
                    up(&block.param) || inside || inverse
                }
            };
        }
        self.depths
    }
}

/// A parsed template, its whitespace control applied.
#[derive(Debug)]
pub struct Template {
    pub(super) program: Program,
}

impl Template {
    pub fn parse(source: &str) -> Result<Template, Refused> {
        let mut parser = Parser {
            tokens: lex(source)?,
            at: 0,
        };
        let mut body = parser.statements()?;
        let (token, line) = parser.next();
        if token != Token::End {
            return Err(refused(line, syntax()));
        }
        strip_program(&mut body, true);
        let mut program = Program {
            body,
            ..Program::default()
        };
        program.mark_depths();
        Ok(Template { program })
    }
}

fn refused(line: usize, what: impl Into<String>) -> Refused {
    Refused {
        line,
        what: what.into(),
    }
}

fn syntax() -> &'static str {
    "a syntax error, or a form of Handlebars that is not reproduced"
}

/// Names `Object.prototype` has: hbs lets a template read them (`allowProtoMethodsByDefault`),
/// and Handlebars finds them on its table of helpers first.
const OBJECT_NAMES: &[&str] = &[
    "__defineGetter__",
    "__defineSetter__",
    "__lookupGetter__",
    "__lookupSetter__",
    "__proto__",
    "constructor",
    "hasOwnProperty",
    "isPrototypeOf",
    "propertyIsEnumerable",
    "toLocaleString",
    "toString",
    "valueOf",
];

/// Handlebars' built-in helpers, which `{{name}}` calls before it looks at the context.
const HELPERS: &[&str] = &[
    "blockHelperMissing",
    "each",
    "helperMissing",
    "if",
    "log",
    "lookup",
    "unless",
    "with",
];

// ---------------------------------------------------------------------------------------
// The lexer

#[derive(Debug, Clone, PartialEq, Eq)]
enum Token {
    Content(String),
    Comment(Strip),
    /// `{{` or `{{&`: its `~`, and whether the value is escaped.
    Open {
        strip: bool,
        escaped: bool,
    },
    /// `{{{`
    OpenUnescaped {
        strip: bool,
    },
    OpenBlock {
        strip: bool,
    },
    OpenEndBlock {
        strip: bool,
    },
    /// `{{else}}` or `{{^}}`
    Inverse(Strip),
    /// `{{else` before more
    OpenInverseChain {
        strip: bool,
    },
    Close {
        strip: bool,
    },
    /// `}}}`
    CloseUnescaped {
        strip: bool,
    },
    /// A path segment; `literal`: written `[name]`.
    Id {
        name: String,
        literal: bool,
    },
    Separator(char),
    /// `@`
    Data,
    End,
}

fn is_space(c: char) -> bool {
    u16::try_from(u32::from(c)).is_ok_and(number::is_js_whitespace)
}

struct Lexer<'a> {
    text: &'a [char],
    at: usize,
    /// How far the lines are counted, and the line there.
    counted: std::cell::Cell<(usize, usize)>,
}

impl Lexer<'_> {
    fn char(&self, offset: usize) -> Option<char> {
        self.text.get(self.at + offset).copied()
    }

    fn starts(&self, offset: usize, with: &str) -> bool {
        with.chars()
            .enumerate()
            .all(|(i, c)| self.char(offset + i) == Some(c))
    }

    /// The offset after the whitespace at `offset`.
    fn spaces(&self, mut offset: usize) -> usize {
        while self.char(offset).is_some_and(is_space) {
            offset += 1;
        }
        offset
    }

    /// `~?}}` at `offset`: whether it has the `~`, and the offset after it.
    fn close(&self, offset: usize) -> Option<(bool, usize)> {
        let strip = self.char(offset) == Some('~');
        let offset = offset + usize::from(strip);
        self.starts(offset, "}}").then_some((strip, offset + 2))
    }

    fn line(&self) -> usize {
        let (from, line) = self.counted.get();
        let line = line
            + (from..self.at)
                .filter(|&i| match self.text[i] {
                    '\n' => true,
                    '\r' => self.text.get(i + 1) != Some(&'\n'),
                    _ => false,
                })
                .count();
        self.counted.set((self.at, line));
        line
    }
}

fn lex(source: &str) -> Result<Vec<(Token, usize)>, Refused> {
    let text: Vec<char> = source.chars().collect();
    let new = |at| Lexer {
        text: &text,
        at,
        counted: std::cell::Cell::new((0, 1)),
    };
    if let Some(at) = text.iter().position(|c| *c == '\0') {
        return Err(refused(new(at).line(), "a NUL character"));
    }
    let mut lexer = new(0);
    let mut tokens = Vec::new();
    while lexer.at < text.len() {
        // `[^\x00]*?(?=(\{\{))`, else the rest.
        let rest = &text[lexer.at..];
        let line = lexer.line();
        let Some(length) = rest.windows(2).position(|pair| pair == ['{', '{']) else {
            tokens.push((Token::Content(rest.iter().collect()), line));
            lexer.at = text.len();
            break;
        };
        let mut content = &rest[..length];
        // `\{{` is text up to the next mustache, `\\{{` a backslash and a mustache.
        let mut escaped = false;
        if content.ends_with(&['\\']) {
            escaped = !content.ends_with(&['\\', '\\']);
            content = &content[..length - 1];
        }
        if !content.is_empty() {
            tokens.push((Token::Content(content.iter().collect()), line));
        }
        lexer.at += length;
        if escaped {
            // `[^\x00]{2,}?(?=(\{\{|\\\{\{|\\\\\{\{|$))`
            let line = lexer.line();
            let mut length = 2;
            while lexer.char(length).is_some()
                && !["{{", "\\{{", "\\\\{{"]
                    .iter()
                    .any(|next| lexer.starts(length, next))
            {
                length += 1;
            }
            let content = &text[lexer.at..lexer.at + length];
            tokens.push((Token::Content(content.iter().collect()), line));
            lexer.at += length;
        } else {
            lex_mustache(&mut lexer, &mut tokens)?;
        }
    }
    tokens.push((Token::End, lexer.line()));
    Ok(tokens)
}

/// The tokens from a `{{` to its `}}` (the lexer's `mu` state).
fn lex_mustache(lexer: &mut Lexer, tokens: &mut Vec<(Token, usize)>) -> Result<(), Refused> {
    loop {
        let line = lexer.line();
        let Some(c) = lexer.char(0) else {
            return Err(refused(line, syntax()));
        };
        if lexer.starts(0, "{{") {
            if lex_open(lexer, tokens)? {
                return Ok(());
            }
            continue;
        }
        let (token, length) = match c {
            '(' | ')' => return Err(refused(line, "a subexpression (`(helper ...)`)")),
            '=' => return Err(refused(line, "a named argument (`name=value`)")),
            '"' | '\'' => return Err(refused(line, "a string literal")),
            '|' => return Err(refused(line, "block parameters (`as |name|`)")),
            '@' => (Token::Data, 1),
            '.' if lexer.char(1) == Some('.') => (id(".."), 2),
            '.' if lexer.char(1).is_some_and(ends_id_or_equals) => (id("."), 1),
            '.' | '/' => (Token::Separator(c), 1),
            '}' | '~' => {
                if lexer.starts(0, "}}}}") {
                    return Err(refused(line, syntax()));
                }
                let unescaped = c == '}' && lexer.close(1).is_some();
                let Some((strip, length)) = lexer.close(usize::from(unescaped)) else {
                    return Err(refused(line, syntax()));
                };
                tokens.push((
                    if unescaped {
                        Token::CloseUnescaped { strip }
                    } else {
                        Token::Close { strip }
                    },
                    line,
                ));
                lexer.at += length;
                return Ok(());
            }
            '[' => segment(lexer, line)?,
            c if is_space(c) => {
                lexer.at += lexer.spaces(0);
                continue;
            }
            _ => word(lexer, line)?,
        };
        tokens.push((token, line));
        lexer.at += length;
    }
}

fn id(name: &str) -> Token {
    Token::Id {
        name: name.to_owned(),
        literal: false,
    }
}

/// `(?=([=~}\s\/.)|]))`, after `.`
fn ends_id_or_equals(c: char) -> bool {
    matches!(c, '=' | '~' | '}' | '/' | '.' | ')' | '|') || is_space(c)
}

/// What opens a mustache at `{{`: true when it is complete (a comment, `{{else}}`).
fn lex_open(lexer: &mut Lexer, tokens: &mut Vec<(Token, usize)>) -> Result<bool, Refused> {
    let line = lexer.line();
    if lexer.starts(0, "{{{{") {
        return Err(refused(line, "a raw block (`{{{{name}}}}`)"));
    }
    let strip = lexer.char(2) == Some('~');
    let after = 2 + usize::from(strip);
    let mut whole = None;
    let (token, length) = match lexer.char(after) {
        Some('>') => return Err(refused(line, "a partial (`{{> name}}`)")),
        Some('#') => match lexer.char(after + 1) {
            Some('>') => return Err(refused(line, "a partial block (`{{#> name}}`)")),
            Some('*') => return Err(refused(line, "a decorator (`{{#* name}}`)")),
            _ => (Token::OpenBlock { strip }, after + 1),
        },
        Some('/') => (Token::OpenEndBlock { strip }, after + 1),
        Some('^') => match lexer.close(lexer.spaces(after + 1)) {
            Some((close, end)) => {
                whole = Some(end);
                (Token::Inverse(Strip { open: strip, close }), end)
            }
            None => return Err(refused(line, "an inverse block (`{{^name}}`)")),
        },
        Some('{') => (Token::OpenUnescaped { strip }, after + 1),
        Some('&') => (
            Token::Open {
                strip,
                escaped: false,
            },
            after + 1,
        ),
        Some('*') => return Err(refused(line, "a decorator (`{{* name}}`)")),
        Some('!') => {
            let long = lexer.starts(after + 1, "--");
            // `[\s\S]*?--(~)?\}\}` from the start, or `[\s\S]*?\}\}`.
            let mut offset = after + 1;
            let end = loop {
                if lexer.char(offset).is_none() {
                    return Err(refused(line, syntax()));
                }
                if long {
                    if lexer.starts(offset, "--")
                        && let Some((_, end)) = lexer.close(offset + 2)
                    {
                        break end;
                    }
                } else if lexer.starts(offset, "}}") {
                    break offset + 2;
                }
                offset += 1;
            };
            whole = Some(end);
            let close = lexer.char(end - 3) == Some('~');
            (Token::Comment(Strip { open: strip, close }), end)
        }
        _ => {
            let word = lexer.spaces(after);
            let end = word + 4;
            if !lexer.starts(word, "else")
                || lexer
                    .char(end)
                    .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_')
            {
                (
                    Token::Open {
                        strip,
                        escaped: true,
                    },
                    after,
                )
            } else if let Some((close, end)) = lexer.close(lexer.spaces(end)) {
                whole = Some(end);
                (Token::Inverse(Strip { open: strip, close }), end)
            } else {
                (Token::OpenInverseChain { strip }, end)
            }
        }
    };
    tokens.push((token, line));
    lexer.at += length;
    Ok(whole.is_some())
}

/// `\[(\\\]|[^\]])*\]`: a segment with an escape (`\\`, `\]`) is refused.
fn segment(lexer: &Lexer, line: usize) -> Result<(Token, usize), Refused> {
    let mut name = String::new();
    loop {
        match lexer.char(1 + name.chars().count()) {
            None => return Err(refused(line, syntax())),
            Some(']') => break,
            Some('\\' | '\n' | '\r' | '\u{2028}' | '\u{2029}') => {
                return Err(refused(
                    line,
                    "a path segment with an escape or a line break",
                ));
            }
            Some(c) => name.push(c),
        }
    }
    let length = name.chars().count() + 2;
    Ok((
        Token::Id {
            name,
            literal: true,
        },
        length,
    ))
}

/// `[^\s!"#%-,\.\/;->@\[-\^`\{-~]+(?=([=~}\s\/.)|]))`, unless a literal's rule comes first.
fn word(lexer: &Lexer, line: usize) -> Result<(Token, usize), Refused> {
    let in_id = |c: char| {
        !is_space(c)
            && !matches!(c, '!' | '"' | '#' | '%'..=',' | '.' | '/' | ';'..='>' | '@' | '['..='^' | '`' | '{'..='~')
    };
    let mut length = 0;
    while lexer.char(length).is_some_and(in_id) {
        length += 1;
    }
    let next = lexer.char(length);
    if length == 0 || !next.is_some_and(ends_id_or_equals) {
        return Err(refused(line, syntax()));
    }
    let name: String = lexer.text[lexer.at..lexer.at + length].iter().collect();
    let ends_literal =
        |c: Option<char>| c.is_some_and(|c| matches!(c, '~' | '}' | ')') || is_space(c));
    if ends_literal(next) && ["true", "false", "undefined", "null"].contains(&name.as_str()) {
        return Err(refused(line, format!("the literal `{name}`")));
    }
    // `-?[0-9]+(?:\.[0-9]+)?(?=([~}\s)]))`
    let digits = |from: usize| {
        let mut to = from;
        while lexer.char(to).is_some_and(|c| c.is_ascii_digit()) {
            to += 1;
        }
        to
    };
    let start = usize::from(lexer.char(0) == Some('-'));
    let whole = digits(start);
    if whole > start {
        let fraction = digits(whole + 1);
        if ends_literal(lexer.char(whole))
            || (lexer.char(whole) == Some('.')
                && fraction > whole + 1
                && ends_literal(lexer.char(fraction)))
        {
            return Err(refused(line, "a number literal"));
        }
    }
    // `as\s+\|`
    if name == "as" && lexer.char(lexer.spaces(length)) == Some('|') {
        return Err(refused(line, "block parameters (`as |name|`)"));
    }
    Ok((id(&name), length))
}

// ---------------------------------------------------------------------------------------
// The parser

struct Parser {
    tokens: Vec<(Token, usize)>,
    at: usize,
}

/// A path with what decides whether `{{path}}` may call a helper.
struct Named {
    path: Path,
    /// `path.original`
    original: String,
    /// One segment of the context itself (`simpleId`).
    simple: bool,
}

struct Inverse {
    strip: Strip,
    program: Program,
}

impl Parser {
    fn peek(&self) -> &Token {
        &self.tokens[self.at].0
    }

    fn next(&mut self) -> (Token, usize) {
        let token = self.tokens[self.at].clone();
        // `End` stays.
        self.at = (self.at + 1).min(self.tokens.len() - 1);
        token
    }

    /// The statements up to a token that starts none.
    fn statements(&mut self) -> Result<Vec<Node>, Refused> {
        let mut body = Vec::new();
        loop {
            match self.peek() {
                Token::Content(_)
                | Token::Comment(_)
                | Token::Open { .. }
                | Token::OpenUnescaped { .. }
                | Token::OpenBlock { .. } => {}
                _ => return Ok(body),
            }
            let (token, line) = self.next();
            body.push(match token {
                Token::Content(text) => Node::Content(Content {
                    value: text.clone(),
                    original: text,
                    left_stripped: false,
                    right_stripped: false,
                }),
                Token::Comment(strip) => Node::Comment(strip),
                Token::Open { strip, escaped } => {
                    let (path, close) = self.mustache(line, false)?;
                    Node::Mustache {
                        path,
                        escaped,
                        strip: Strip { open: strip, close },
                    }
                }
                Token::OpenUnescaped { strip } => {
                    let (path, close) = self.mustache(line, true)?;
                    Node::Mustache {
                        path,
                        escaped: false,
                        strip: Strip { open: strip, close },
                    }
                }
                Token::OpenBlock { strip } => {
                    let (helper, original, param, close) = self.block_head()?;
                    let mut block = self.block(helper, param, Strip { open: strip, close })?;
                    let (token, line) = self.next();
                    let Token::OpenEndBlock { strip } = token else {
                        return Err(refused(line, syntax()));
                    };
                    let name = self.path()?;
                    let (Token::Close { strip: close }, _) = self.next() else {
                        return Err(refused(line, syntax()));
                    };
                    if name.original != original {
                        return Err(refused(
                            line,
                            format!("`{{{{/{}}}}}` closing `{original}`", name.original),
                        ));
                    }
                    let strip = Strip { open: strip, close };
                    block.close_strip = strip;
                    if let Some(Program {
                        body,
                        chained: true,
                        ..
                    }) = &mut block.inverse
                        && let Some(Node::Block(first)) = body.first_mut()
                    {
                        first.close_strip = strip;
                    }
                    Node::Block(Box::new(block))
                }
                _ => unreachable!("statements() peeked at the token"),
            });
        }
    }

    /// The path of `{{path}}` or `{{{path}}}` and the closing delimiter's `~`.
    fn mustache(&mut self, line: usize, unescaped: bool) -> Result<(Path, bool), Refused> {
        let named = self.path()?;
        let strip = match (self.next().0, unescaped) {
            (Token::Close { strip }, false) | (Token::CloseUnescaped { strip }, true) => strip,
            (Token::Id { .. } | Token::Data, _) => {
                return Err(refused(
                    line,
                    format!("a call of the helper `{}` with arguments", named.original),
                ));
            }
            _ => return Err(refused(line, syntax())),
        };
        if named.simple && HELPERS.contains(&named.original.as_str()) {
            return Err(refused(
                line,
                format!("a call of the helper `{}`", named.original),
            ));
        }
        Ok((named.path, strip))
    }

    /// `name param}}` of a block or an `{{else ...}}`: also the name as written and the `~`.
    fn block_head(&mut self) -> Result<(Helper, String, Path, bool), Refused> {
        let line = self.tokens[self.at].1;
        let name = self.path()?;
        let helper = match name.original.as_str() {
            "if" if name.simple => Helper::If,
            "unless" if name.simple => Helper::Unless,
            "each" if name.simple => Helper::Each,
            other => {
                return Err(refused(
                    line,
                    format!("a block of `{other}` (only `if`, `unless` and `each` are)"),
                ));
            }
        };
        let param = self.path()?;
        match self.next().0 {
            Token::Close { strip } => Ok((helper, name.original, param.path, strip)),
            _ => Err(refused(
                line,
                format!("`{}` with more than one argument", name.original),
            )),
        }
    }

    /// A block after its opening mustache, up to what closes it.
    fn block(&mut self, helper: Helper, param: Path, open: Strip) -> Result<Block, Refused> {
        let program = Program {
            body: self.statements()?,
            ..Program::default()
        };
        let inverse = self.inverse()?;
        // `prepareBlock`: an `{{else if}}`'s block closes where the next `{{else}}` starts.
        let (inverse, inverse_strip) = match inverse {
            Some(Inverse { strip, program }) => (Some(program), strip),
            None => (None, Strip::default()),
        };
        Ok(Block {
            helper,
            param,
            program,
            inverse,
            open_strip: open,
            inverse_strip,
            close_strip: Strip::default(),
        })
    }

    /// `inverseChain`: `{{else}}` or `{{^}}` and its program, or `{{else if x}}`.
    fn inverse(&mut self) -> Result<Option<Inverse>, Refused> {
        match self.peek().clone() {
            Token::Inverse(strip) => {
                self.next();
                Ok(Some(Inverse {
                    strip,
                    program: Program {
                        body: self.statements()?,
                        ..Program::default()
                    },
                }))
            }
            Token::OpenInverseChain { strip } => {
                self.next();
                let (helper, _, param, close) = self.block_head()?;
                let strip = Strip { open: strip, close };
                let mut block = self.block(helper, param, strip)?;
                if let Some(inverse) = &mut block.inverse {
                    block.close_strip = block.inverse_strip;
                    if inverse.chained
                        && let Some(Node::Block(first)) = inverse.body.first_mut()
                    {
                        first.close_strip = block.inverse_strip;
                    }
                }
                Ok(Some(Inverse {
                    strip,
                    program: Program {
                        body: vec![Node::Block(Box::new(block))],
                        chained: true,
                        ..Program::default()
                    },
                }))
            }
            _ => Ok(None),
        }
    }

    /// `preparePath`
    fn path(&mut self) -> Result<Named, Refused> {
        let line = self.tokens[self.at].1;
        let data = *self.peek() == Token::Data;
        if data {
            self.next();
        }
        let mut original = String::new();
        let mut parts: Vec<JsString> = Vec::new();
        let mut depth = 0;
        loop {
            let (Token::Id { name, literal }, _) = self.next() else {
                return Err(refused(line, syntax()));
            };
            original.push_str(&name);
            if !literal && [".", "..", "this"].contains(&name.as_str()) {
                if !parts.is_empty() {
                    return Err(refused(line, syntax()));
                }
                depth += usize::from(name == "..");
            } else {
                if OBJECT_NAMES.contains(&name.as_str()) {
                    return Err(refused(
                        line,
                        format!("`{name}`, which every object inherits"),
                    ));
                }
                parts.push(JsString::from(name.as_str()));
            }
            match self.peek() {
                Token::Separator(c) => original.push(*c),
                _ => break,
            }
            self.next();
        }
        if data {
            let data = match original.as_str() {
                "index" => Data::Index,
                "key" => Data::Key,
                "first" => Data::First,
                "last" => Data::Last,
                _ => {
                    return Err(refused(
                        line,
                        format!("`@{original}` (only `@index`, `@key`, `@first` and `@last` are)"),
                    ));
                }
            };
            return Ok(Named {
                path: Path::Data(data),
                original: format!("@{original}"),
                simple: false,
            });
        }
        let simple = parts.len() == 1 && depth == 0 && !scoped(&original);
        Ok(Named {
            path: Path::Context { depth, parts },
            original,
            simple,
        })
    }
}

/// `scopedId`: `/^\.|this\b/`
fn scoped(original: &str) -> bool {
    original.starts_with('.')
        || original.match_indices("this").any(|(at, _)| {
            !original[at + 4..]
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_')
        })
}

// ---------------------------------------------------------------------------------------
// Whitespace control

/// What a statement asks of the text around it.
#[derive(Clone, Copy, Default)]
struct Standalone {
    strip: Strip,
    open: bool,
    close: bool,
    inline: bool,
}

/// `WhitespaceControl.prototype.Program`
fn strip_program(body: &mut [Node], root: bool) {
    for i in 0..body.len() {
        let wanted = match &mut body[i] {
            Node::Content(_) => continue,
            Node::Mustache { strip, .. } => Standalone {
                strip: *strip,
                ..Standalone::default()
            },
            Node::Comment(strip) => Standalone {
                strip: *strip,
                inline: true,
                ..Standalone::default()
            },
            Node::Block(block) => strip_block(block),
        };
        let previous = is_previous_space(body, i, root);
        let next = is_next_space(body, Some(i), root);
        if wanted.strip.close {
            omit_right(body, Some(i), true);
        }
        if wanted.strip.open {
            omit_left(body, i, true);
        }
        if wanted.inline && previous && next {
            omit_right(body, Some(i), false);
            omit_left(body, i, false);
        }
        if wanted.open && previous {
            if let Node::Block(block) = &mut body[i] {
                omit_right(&mut block.program.body, None, false);
            }
            omit_left(body, i, false);
        }
        if wanted.close && next {
            omit_right(body, Some(i), false);
            if let Node::Block(block) = &mut body[i] {
                let last = block.inverse.as_mut().unwrap_or(&mut block.program);
                let end = last.body.len();
                omit_left(&mut last.body, end, false);
            }
        }
    }
}

/// `WhitespaceControl.prototype.BlockStatement`
fn strip_block(block: &mut Block) -> Standalone {
    strip_program(&mut block.program.body, false);
    if let Some(inverse) = &mut block.inverse {
        strip_program(&mut inverse.body, false);
    }
    let program = &mut block.program.body;
    // The program of the first `{{else if}}` stands for the whole chain, first and last.
    let mut inverse = match &mut block.inverse {
        Some(Program {
            body,
            chained: true,
            ..
        }) => match body.first_mut() {
            Some(Node::Block(first)) => Some(&mut first.program.body),
            _ => None,
        },
        Some(inverse) => Some(&mut inverse.body),
        None => None,
    };
    let wanted = Standalone {
        strip: Strip {
            open: block.open_strip.open,
            close: block.close_strip.close,
        },
        open: is_next_space(program, None, false),
        close: {
            let last: &[Node] = match &inverse {
                Some(inverse) => inverse,
                None => program,
            };
            is_previous_space(last, last.len(), false)
        },
        inline: false,
    };
    if block.open_strip.close {
        omit_right(program, None, true);
    }
    let end = program.len();
    if let Some(inverse) = &mut inverse {
        if block.inverse_strip.open {
            omit_left(program, end, true);
        }
        if block.inverse_strip.close {
            omit_right(inverse, None, true);
        }
        if block.close_strip.open {
            let end = inverse.len();
            omit_left(inverse, end, true);
        }
        if is_previous_space(program, end, false) && is_next_space(inverse, None, false) {
            omit_left(program, end, false);
            omit_right(inverse, None, false);
        }
    } else if block.close_strip.open {
        omit_left(program, end, true);
    }
    wanted
}

/// The text before statement `i` ends its line (`\n` in its trailing whitespace; for the
/// root's first statement, also only whitespace).
fn is_previous_space(body: &[Node], i: usize, root: bool) -> bool {
    match i.checked_sub(1).map(|previous| &body[previous]) {
        None => root,
        Some(Node::Content(content)) => {
            let text = &content.original;
            let space = &text[text.trim_end_matches(is_space).len()..];
            space.contains('\n') || (root && i == 1 && space.len() == text.len())
        }
        Some(_) => false,
    }
}

/// The text after statement `i` (`None`: the first statement) starts with the rest of a line.
fn is_next_space(body: &[Node], i: Option<usize>, root: bool) -> bool {
    let next = i.map_or(0, |i| i + 1);
    match body.get(next) {
        None => root,
        Some(Node::Content(content)) => {
            let text = &content.original;
            let space = &text[..text.len() - text.trim_start_matches(is_space).len()];
            space.contains('\n') || (root && next + 1 == body.len() && space.len() == text.len())
        }
        Some(_) => false,
    }
}

fn omit_right(body: &mut [Node], i: Option<usize>, all: bool) {
    if let Some(Node::Content(content)) = body.get_mut(i.map_or(0, |i| i + 1)) {
        if !all && content.right_stripped {
            return;
        }
        // `/^\s+/`, or `/^[ \t]*\r?\n?/`
        let rest = if all {
            content.value.trim_start_matches(is_space)
        } else {
            let rest = content.value.trim_start_matches([' ', '\t']);
            let rest = rest.strip_prefix('\r').unwrap_or(rest);
            rest.strip_prefix('\n').unwrap_or(rest)
        };
        content.right_stripped = rest.len() != content.value.len();
        content.value = rest.to_owned();
    }
}

fn omit_left(body: &mut [Node], i: usize, all: bool) {
    if let Some(Node::Content(content)) = i.checked_sub(1).and_then(|i| body.get_mut(i)) {
        if !all && content.left_stripped {
            return;
        }
        let rest = if all {
            content.value.trim_end_matches(is_space)
        } else {
            content.value.trim_end_matches([' ', '\t'])
        };
        content.left_stripped = rest.len() != content.value.len();
        content.value.truncate(rest.len());
    }
}
