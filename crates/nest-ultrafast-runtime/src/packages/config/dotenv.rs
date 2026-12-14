//! dotenv 18.0.3's `parse(src)`, the parser `@nestjs/config` reads env files with
//! (`getDefaultParser()`: no options, so the regular-expression parser, not the
//! `fast` scanner).
//!
//! The parser runs one regular expression over the file, globally and multi-line:
//!
//! ```text
//! /(?:^|^)\s*(?:export\s+)?([\w.-]+)(?:\s*=\s*?|:\s+?)(\s*'(?:\\'|[^'])*'|\s*"(?:\\"|[^"])*"|\s*`(?:\\`|[^`])*`|[^#\r\n]+)?\s*(?:#.*)?(?:$|$)/gm
//! ```
//!
//! after turning `\r\n` and `\r` into `\n`. Each match is a variable: the value is
//! trimmed, loses its quotes (`/^(['"`])([\s\S]*)\1$/gm`), and, when it started with a
//! double quote, gets `\n` and `\r` escapes turned into the characters. A later
//! definition of a name replaces an earlier one.
//!
//! The expression backtracks in ways that decide real results (`\s*` crosses lines, so
//! `KEY\n=value` is a variable; an unterminated `"` makes the parser look for a closing
//! quote further down the file and give up), so it is matched here by a small
//! backtracking matcher with JavaScript's rules (`\s`, `\w`, `.`, `^` and `$` of a
//! regular expression without the `u` flag, over UTF-16 code units), not by hand-written
//! rules.

use std::cell::RefCell;

/// The variables of an env file, in the order of their first definition.
pub fn parse(bytes: &[u8]) -> Vec<(String, String)> {
    // `Buffer#toString()`: UTF-8 with replacement characters, a BOM kept.
    let text: Vec<u16> = String::from_utf8_lossy(bytes).encode_utf16().collect();
    let text = normalize_newlines(&text);
    let line = line_pattern();
    let mut out: Vec<(Vec<u16>, Vec<u16>)> = Vec::new();
    let mut last_index = 0;
    while last_index <= text.len() {
        let Some((start, captures)) = (last_index..=text.len())
            .find_map(|at| Matcher::new(&text).at(&line, at).map(|c| (at, c)))
        else {
            break;
        };
        let (_, end) = captures[0].expect("the whole match");
        let key = slice(&text, captures[1]);
        let value = value(&slice(&text, captures[2]));
        match out.iter_mut().find(|(k, _)| *k == key) {
            Some(entry) => entry.1 = value,
            None => out.push((key, value)),
        }
        // A match is never empty (a name has one character at least).
        last_index = if end > start { end } else { end + 1 };
    }
    out.into_iter()
        .map(|(k, v)| (String::from_utf16_lossy(&k), String::from_utf16_lossy(&v)))
        .collect()
}

fn slice(text: &[u16], range: Option<(usize, usize)>) -> Vec<u16> {
    range.map_or_else(Vec::new, |(from, to)| text[from..to].to_vec())
}

/// `src.replace(/\r\n?/gm, '\n')`
fn normalize_newlines(text: &[u16]) -> Vec<u16> {
    let mut out = Vec::with_capacity(text.len());
    let mut i = 0;
    while i < text.len() {
        if text[i] == u16::from(b'\r') {
            out.push(u16::from(b'\n'));
            i += if text.get(i + 1) == Some(&u16::from(b'\n')) {
                2
            } else {
                1
            };
        } else {
            out.push(text[i]);
            i += 1;
        }
    }
    out
}

/// What a match's value becomes: trimmed, unquoted, and with `\n`/`\r` escapes of a
/// double-quoted value.
fn value(raw: &[u16]) -> Vec<u16> {
    let trimmed = trim(raw);
    let double_quoted = trimmed.first() == Some(&u16::from(b'"'));
    let mut value = unquote(trimmed);
    if double_quoted {
        value = replace_escape(&value, b'n', b'\n');
        value = replace_escape(&value, b'r', b'\r');
    }
    value
}

/// `String.prototype.trim`: white space and line terminators at both ends.
fn trim(text: &[u16]) -> &[u16] {
    let start = text
        .iter()
        .position(|&c| !is_space(c))
        .unwrap_or(text.len());
    let end = text
        .iter()
        .rposition(|&c| !is_space(c))
        .map_or(start, |i| i + 1);
    &text[start..end]
}

/// `value.replace(/^(['"`])([\s\S]*)\1$/gm, '$2')`: from each line start whose
/// character is a quote, the longest run up to the same quote at a line end loses both.
fn unquote(text: &[u16]) -> Vec<u16> {
    let mut out = Vec::with_capacity(text.len());
    let mut copied = 0;
    let mut at = 0;
    while at < text.len() {
        let line_start = at == 0 || is_line_terminator(text[at - 1]);
        let quote = text[at];
        if line_start && is_quote(quote) {
            let close = (at + 1..text.len()).rev().find(|&j| {
                text[j] == quote && (j + 1 == text.len() || is_line_terminator(text[j + 1]))
            });
            if let Some(close) = close {
                out.extend_from_slice(&text[copied..at]);
                out.extend_from_slice(&text[at + 1..close]);
                copied = close + 1;
                at = close + 1;
                continue;
            }
        }
        at += 1;
    }
    out.extend_from_slice(&text[copied..]);
    out
}

/// `value.replace(/\\<letter>/g, <character>)`
fn replace_escape(text: &[u16], letter: u8, character: u8) -> Vec<u16> {
    let mut out = Vec::with_capacity(text.len());
    let mut i = 0;
    while i < text.len() {
        if text[i] == u16::from(b'\\') && text.get(i + 1) == Some(&u16::from(letter)) {
            out.push(u16::from(character));
            i += 2;
        } else {
            out.push(text[i]);
            i += 1;
        }
    }
    out
}

fn is_quote(c: u16) -> bool {
    c == u16::from(b'\'') || c == u16::from(b'"') || c == u16::from(b'`')
}

/// `\s` of a JavaScript regular expression: white space and line terminators.
fn is_space(c: u16) -> bool {
    matches!(
        c,
        0x09..=0x0d | 0x20 | 0xa0 | 0x1680 | 0x2000..=0x200a | 0x2028 | 0x2029 | 0x202f | 0x205f | 0x3000 | 0xfeff
    )
}

/// `\w`: ASCII letters, digits and `_`.
fn is_word(c: u16) -> bool {
    matches!(c, 0x30..=0x39 | 0x41..=0x5a | 0x61..=0x7a | 0x5f)
}

/// What `.`, `^` and `$` (multi-line) treat as the end of a line.
fn is_line_terminator(c: u16) -> bool {
    matches!(c, 0x0a | 0x0d | 0x2028 | 0x2029)
}

/// A node of a regular expression.
enum Node {
    /// `^` (multi-line)
    LineStart,
    /// `$` (multi-line)
    LineEnd,
    Char(fn(u16) -> bool),
    Seq(Vec<Node>),
    Alt(Vec<Node>),
    Repeat {
        node: Box<Node>,
        min: usize,
        greedy: bool,
    },
    /// A capturing group.
    Group(usize, Box<Node>),
}

fn lit(c: u8) -> fn(u16) -> bool {
    match c {
        b'\'' => |c| c == u16::from(b'\''),
        b'"' => |c| c == u16::from(b'"'),
        b'`' => |c| c == u16::from(b'`'),
        b'\\' => |c| c == u16::from(b'\\'),
        b'=' => |c| c == u16::from(b'='),
        b':' => |c| c == u16::from(b':'),
        b'#' => |c| c == u16::from(b'#'),
        _ => unreachable!("only the characters of the pattern"),
    }
}

fn star(node: Node, greedy: bool) -> Node {
    Node::Repeat {
        node: Box::new(node),
        min: 0,
        greedy,
    }
}

fn plus(node: Node, greedy: bool) -> Node {
    Node::Repeat {
        node: Box::new(node),
        min: 1,
        greedy,
    }
}

fn optional(node: Node) -> Node {
    Node::Alt(vec![node, Node::Seq(Vec::new())])
}

fn word(text: &str) -> Node {
    Node::Seq(
        text.bytes()
            .map(|b| match b {
                b'e' => Node::Char(|c| c == u16::from(b'e')),
                b'x' => Node::Char(|c| c == u16::from(b'x')),
                b'p' => Node::Char(|c| c == u16::from(b'p')),
                b'o' => Node::Char(|c| c == u16::from(b'o')),
                b'r' => Node::Char(|c| c == u16::from(b'r')),
                b't' => Node::Char(|c| c == u16::from(b't')),
                _ => unreachable!("only `export`"),
            })
            .collect(),
    )
}

/// A quoted value: `\s*Q(?:\\Q|[^Q])*Q`.
fn quoted(quote: u8) -> Node {
    let q = lit(quote);
    let not_q: fn(u16) -> bool = match quote {
        b'\'' => |c| c != u16::from(b'\''),
        b'"' => |c| c != u16::from(b'"'),
        _ => |c| c != u16::from(b'`'),
    };
    Node::Seq(vec![
        star(Node::Char(is_space), true),
        Node::Char(q),
        star(
            Node::Alt(vec![
                Node::Seq(vec![Node::Char(lit(b'\\')), Node::Char(q)]),
                Node::Char(not_q),
            ]),
            true,
        ),
        Node::Char(q),
    ])
}

/// dotenv's `LINE` expression.
fn line_pattern() -> Node {
    let space = || Node::Char(is_space);
    Node::Seq(vec![
        Node::LineStart,
        star(space(), true),
        optional(Node::Seq(vec![word("export"), plus(space(), true)])),
        Node::Group(
            1,
            Box::new(plus(
                Node::Char(|c| is_word(c) || c == u16::from(b'.') || c == u16::from(b'-')),
                true,
            )),
        ),
        Node::Alt(vec![
            Node::Seq(vec![
                star(space(), true),
                Node::Char(lit(b'=')),
                star(space(), false),
            ]),
            Node::Seq(vec![Node::Char(lit(b':')), plus(space(), false)]),
        ]),
        optional(Node::Group(
            2,
            Box::new(Node::Alt(vec![
                quoted(b'\''),
                quoted(b'"'),
                quoted(b'`'),
                plus(
                    Node::Char(|c| c != u16::from(b'#') && c != 0x0d && c != 0x0a),
                    true,
                ),
            ])),
        )),
        star(space(), true),
        optional(Node::Seq(vec![
            Node::Char(lit(b'#')),
            star(Node::Char(|c| !is_line_terminator(c)), true),
        ])),
        Node::LineEnd,
    ])
}

type Captures = [Option<(usize, usize)>; 3];

/// A backtracking match over UTF-16 code units, in the order a JavaScript regular
/// expression tries its alternatives and repetitions.
struct Matcher<'t> {
    text: &'t [u16],
    captures: RefCell<Captures>,
}

impl<'t> Matcher<'t> {
    fn new(text: &'t [u16]) -> Self {
        Matcher {
            text,
            captures: RefCell::new([None; 3]),
        }
    }

    /// The captures of a match of `node` that starts at `at`.
    fn at(&self, node: &Node, at: usize) -> Option<Captures> {
        let mut end = None;
        if self.run(node, at, &mut |p| {
            end = Some(p);
            true
        }) {
            let mut captures = *self.captures.borrow();
            captures[0] = Some((at, end.expect("set on success")));
            Some(captures)
        } else {
            None
        }
    }

    /// Matches `node` at `at`, then calls `next` with where it ended, trying each way
    /// `node` can match until `next` accepts one.
    fn run(&self, node: &Node, at: usize, next: &mut dyn FnMut(usize) -> bool) -> bool {
        let text = self.text;
        match node {
            Node::LineStart => (at == 0 || is_line_terminator(text[at - 1])) && next(at),
            Node::LineEnd => (at == text.len() || is_line_terminator(text[at])) && next(at),
            Node::Char(class) => at < text.len() && class(text[at]) && next(at + 1),
            Node::Seq(nodes) => self.seq(nodes, at, next),
            Node::Alt(nodes) => nodes.iter().any(|node| self.run(node, at, next)),
            Node::Repeat { node, min, greedy } => self.repeat(node, *min, *greedy, 0, at, next),
            Node::Group(index, inner) => self.run(inner, at, &mut |end| {
                let before = self.captures.borrow()[*index];
                self.captures.borrow_mut()[*index] = Some((at, end));
                if next(end) {
                    return true;
                }
                self.captures.borrow_mut()[*index] = before;
                false
            }),
        }
    }

    fn seq(&self, nodes: &[Node], at: usize, next: &mut dyn FnMut(usize) -> bool) -> bool {
        match nodes.split_first() {
            None => next(at),
            Some((first, rest)) => self.run(first, at, &mut |end| self.seq(rest, end, next)),
        }
    }

    fn repeat(
        &self,
        node: &Node,
        min: usize,
        greedy: bool,
        count: usize,
        at: usize,
        next: &mut dyn FnMut(usize) -> bool,
    ) -> bool {
        // Every repeated node of the pattern consumes a character, so an iteration is
        // never empty.
        let again = |next: &mut dyn FnMut(usize) -> bool| {
            self.run(node, at, &mut |end| {
                self.repeat(node, min, greedy, count + 1, end, next)
            })
        };
        // A greedy repetition tries one more iteration first, a lazy one stopping.
        let order = if greedy { [true, false] } else { [false, true] };
        order.into_iter().any(|iterate| {
            if iterate {
                again(&mut *next)
            } else {
                count >= min && next(at)
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::parse;

    fn parsed(text: &str) -> Vec<(String, String)> {
        parse(text.as_bytes())
    }

    fn get(text: &str, key: &str) -> Option<String> {
        parsed(text)
            .into_iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v)
    }

    #[test]
    fn plain_quoted_and_commented_values() {
        let text = "A=1\nexport B = two words  \nC='single # kept'\nD=\"x\\ny\"\nE=v # comment\nF=v#tight\nG=\nH: colon\nI : no\n";
        assert_eq!(get(text, "A").as_deref(), Some("1"));
        assert_eq!(get(text, "B").as_deref(), Some("two words"));
        assert_eq!(get(text, "C").as_deref(), Some("single # kept"));
        assert_eq!(get(text, "D").as_deref(), Some("x\ny"));
        assert_eq!(get(text, "E").as_deref(), Some("v"));
        assert_eq!(get(text, "F").as_deref(), Some("v"));
        assert_eq!(get(text, "G").as_deref(), Some(""));
        assert_eq!(get(text, "H").as_deref(), Some("colon"));
        assert_eq!(get(text, "I"), None);
    }

    #[test]
    fn backtracking_decides_multi_line_and_unterminated_values() {
        assert_eq!(get("M=\"a\nb\"\n", "M").as_deref(), Some("a\nb"));
        // The opening quote finds no closing quote at a line end: the value is the rest
        // of the line, quote included.
        assert_eq!(
            get("U=\"abc\nV=\"say \\\"hi\\\"\"\n", "U").as_deref(),
            Some("\"abc")
        );
        assert_eq!(
            get("U=\"abc\nV=\"say \\\"hi\\\"\"\n", "V").as_deref(),
            Some("say \\\"hi\\\"")
        );
        // `\s*` before `=` crosses the line.
        assert_eq!(get("K\n=v\n", "K").as_deref(), Some("v"));
        assert_eq!(get("Q='a' b\n", "Q").as_deref(), Some("'a' b"));
    }

    #[test]
    fn carriage_returns_and_duplicates() {
        assert_eq!(
            parsed("A=1\r\nB=2\rA=3\n"),
            [
                ("A".to_owned(), "3".to_owned()),
                ("B".to_owned(), "2".to_owned())
            ]
        );
    }
}
