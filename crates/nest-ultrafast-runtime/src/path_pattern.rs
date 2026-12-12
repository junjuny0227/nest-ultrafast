//! path-to-regexp 8 paths beyond what the router handles ([`crate::router`]): the
//! syntax Nest's `setGlobalPrefix(prefix, { exclude })` and Express's `app.use()` and
//! `app.all()` read (text, `:name` parameters, `*name` wildcards, `{...}` optional
//! groups, `\` escapes), matched the way `pathToRegexp(path, options)` compiles it with
//! Express's and Nest's options: case-insensitive, one optional trailing slash.

/// A token of a path.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Token {
    Text(String),
    Param,
    Wildcard,
    Group(Vec<Token>),
}

/// One alternative of a path with its groups expanded.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Piece {
    Text(Vec<char>),
    /// One or more characters other than `/`; other than `except` (the one-character
    /// text before it in its segment), and never starting `avoid` (a longer such
    /// text), as path-to-regexp's `negate()` builds it.
    Param {
        except: Option<char>,
        avoid: Vec<char>,
    },
    /// One or more characters of any kind.
    Wildcard,
}

/// A parsed path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PathPattern {
    alternatives: Vec<Vec<Piece>>,
}

impl PathPattern {
    /// path-to-regexp's `parse()`. The error is the message of the `TypeError` it
    /// throws.
    pub fn parse(path: &str) -> Result<PathPattern, String> {
        let chars: Vec<char> = path.chars().collect();
        let mut at = 0;
        let tokens = sequence(&chars, &mut at, false)?;
        Ok(PathPattern {
            alternatives: expand(&tokens).iter().map(|t| pieces(t)).collect(),
        })
    }

    /// `pathToRegexp(path).regexp.test(text)` (`end: true`, `trailing: true`,
    /// case-insensitive): the whole of `text`, with one optional trailing slash.
    pub fn matches(&self, text: &str) -> bool {
        let text: Vec<char> = text.chars().collect();
        self.alternatives.iter().any(|pieces| {
            ends(pieces, &text, 0)
                .into_iter()
                .any(|end| end == text.len() || (end + 1 == text.len() && text[end] == '/'))
        })
    }

    /// With `end: false` (`app.use(path, ...)`): a prefix of `text` that ends at a `/`
    /// or at the end.
    pub fn matches_start(&self, text: &str) -> bool {
        let text: Vec<char> = text.chars().collect();
        self.alternatives.iter().any(|pieces| {
            ends(pieces, &text, 0)
                .into_iter()
                .any(|end| end == text.len() || text[end] == '/')
        })
    }
}

fn is_id_start(c: char) -> bool {
    c == '$' || c == '_' || c.is_alphabetic()
}

fn is_id_continue(c: char) -> bool {
    c == '$' || c == '\u{200c}' || c == '\u{200d}' || c.is_alphanumeric() || c == '_'
}

/// A parameter's or wildcard's name: an identifier or a quoted string.
fn name(chars: &[char], at: &mut usize) -> Result<(), String> {
    if chars.get(*at) == Some(&'"') {
        *at += 1;
        let start = *at;
        while *at < chars.len() && chars[*at] != '"' {
            if chars[*at] == '\\' {
                *at += 1;
            }
            *at += 1;
        }
        if *at >= chars.len() || *at == start {
            return Err(format!("Missing parameter name at index {}", *at));
        }
        *at += 1;
        return Ok(());
    }
    if !chars.get(*at).copied().is_some_and(is_id_start) {
        return Err(format!("Missing parameter name at index {}", *at));
    }
    *at += 1;
    while chars.get(*at).copied().is_some_and(is_id_continue) {
        *at += 1;
    }
    Ok(())
}

fn sequence(chars: &[char], at: &mut usize, closing: bool) -> Result<Vec<Token>, String> {
    let mut tokens = Vec::new();
    let mut text = String::new();
    let flush = |text: &mut String, tokens: &mut Vec<Token>| {
        if !text.is_empty() {
            tokens.push(Token::Text(std::mem::take(text)));
        }
    };
    while *at < chars.len() {
        let c = chars[*at];
        match c {
            '}' if closing => {
                flush(&mut text, &mut tokens);
                *at += 1;
                return Ok(tokens);
            }
            '\\' => {
                if let Some(&next) = chars.get(*at + 1) {
                    text.push(next);
                }
                *at += 2;
            }
            ':' | '*' => {
                flush(&mut text, &mut tokens);
                *at += 1;
                name(chars, at)?;
                tokens.push(if c == ':' {
                    Token::Param
                } else {
                    Token::Wildcard
                });
            }
            '{' => {
                flush(&mut text, &mut tokens);
                *at += 1;
                tokens.push(Token::Group(sequence(chars, at, true)?));
            }
            '(' | ')' | '[' | ']' | '?' | '+' | '!' | '}' => {
                return Err(format!("Unexpected {c} at index {}", *at));
            }
            _ => {
                text.push(c);
                *at += 1;
            }
        }
    }
    if closing {
        return Err(format!("Unexpected END at index {}, expected }}", *at));
    }
    flush(&mut text, &mut tokens);
    Ok(tokens)
}

/// Every sequence an optional group expands to (path-to-regexp's `flatten`): with
/// each group, then without it.
fn expand(tokens: &[Token]) -> Vec<Vec<Token>> {
    let Some((first, rest)) = tokens.split_first() else {
        return vec![Vec::new()];
    };
    let tails = expand(rest);
    let heads: Vec<Vec<Token>> = match first {
        Token::Group(inner) => {
            let mut heads = expand(inner);
            heads.push(Vec::new());
            heads
        }
        token => vec![vec![token.clone()]],
    };
    heads
        .into_iter()
        .flat_map(|head| {
            tails.iter().map(move |tail| {
                let mut sequence = head.clone();
                sequence.extend(tail.iter().cloned());
                sequence
            })
        })
        .collect()
}

/// path-to-regexp's `toRegExpSource`, as pieces to match.
fn pieces(tokens: &[Token]) -> Vec<Piece> {
    let mut pieces = Vec::new();
    let mut backtrack = String::new();
    let mut safe_segment = true;
    for token in tokens {
        match token {
            Token::Text(value) => {
                pieces.push(Piece::Text(value.chars().collect()));
                backtrack.push_str(value);
                safe_segment |= value.contains('/');
            }
            Token::Param => {
                let back: Vec<char> = if safe_segment {
                    Vec::new()
                } else {
                    backtrack.chars().collect()
                };
                pieces.push(match back.len() {
                    0 => Piece::Param {
                        except: None,
                        avoid: Vec::new(),
                    },
                    1 => Piece::Param {
                        except: Some(back[0]),
                        avoid: Vec::new(),
                    },
                    _ => Piece::Param {
                        except: None,
                        avoid: back,
                    },
                });
                backtrack.clear();
                safe_segment = false;
            }
            Token::Wildcard => {
                pieces.push(Piece::Wildcard);
                backtrack.clear();
                safe_segment = false;
            }
            Token::Group(_) => unreachable!("groups are expanded first"),
        }
    }
    pieces
}

/// Case-insensitive comparison of one character (the regular expression's `i` flag).
fn same(a: char, b: char) -> bool {
    a == b || a.to_lowercase().eq(b.to_lowercase())
}

fn starts_with(text: &[char], prefix: &[char]) -> bool {
    text.len() >= prefix.len() && text.iter().zip(prefix).all(|(a, b)| same(*a, *b))
}

/// Every position in `text` where `pieces` can end when they start at `start`.
fn ends(pieces: &[Piece], text: &[char], start: usize) -> Vec<usize> {
    let Some((first, rest)) = pieces.split_first() else {
        return vec![start];
    };
    let rest_of = |position: usize| ends(rest, text, position);
    match first {
        Piece::Text(value) => {
            if starts_with(&text[start..], value) {
                rest_of(start + value.len())
            } else {
                Vec::new()
            }
        }
        Piece::Wildcard => (start + 1..=text.len()).rev().flat_map(rest_of).collect(),
        Piece::Param { except, avoid } => {
            let mut end = start;
            while end < text.len()
                && text[end] != '/'
                && !except.is_some_and(|c| same(c, text[end]))
                && (avoid.is_empty() || !starts_with(&text[end..], avoid))
            {
                end += 1;
            }
            (start + 1..=end).rev().flat_map(rest_of).collect()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(path: &str) -> PathPattern {
        PathPattern::parse(path).unwrap()
    }

    #[test]
    fn text_and_parameters() {
        assert!(p("/cats").matches("/Cats/"));
        assert!(!p("/cats").matches("/cats/x"));
        assert!(p("/cats/:id").matches("/cats/:id"));
        assert!(!p("/cats/:id").matches("/cats/"));
        assert!(!p("/cats/:id").matches("/cats/a/b"));
        assert!(p("/:from-:to").matches("/1-2-3"));
        assert!(!p("/:from-:to").matches("/12"));
    }

    #[test]
    fn wildcards_and_groups() {
        assert!(p("/a/*rest").matches("/a/b/c"));
        assert!(!p("/a/*rest").matches("/a/"));
        assert!(p("/a{/*rest}").matches("/a"));
        assert!(p("/a/{*rest}").matches("/a/"));
        assert!(!p("/a/{*rest}").matches("/a"));
        assert!(p("/a{/*rest}").matches("/a/b/c"));
        assert!(p("/a\\:b").matches("/a:b"));
    }

    #[test]
    fn prefixes_end_at_a_segment() {
        assert!(p("/api/v1").matches_start("/api/v1"));
        assert!(p("/api/v1").matches_start("/API/v1/x/y"));
        assert!(p("/api/v1").matches_start("/api/v1/"));
        assert!(!p("/api/v1").matches_start("/api/v1x"));
        assert!(!p("/api/v1").matches_start("/api"));
    }

    #[test]
    fn errors_like_path_to_regexp() {
        assert!(PathPattern::parse("/a(b)").is_err());
        assert!(PathPattern::parse("/a/:").is_err());
        assert!(PathPattern::parse("/a{b").is_err());
        assert!(PathPattern::parse("/a?").is_err());
    }
}
