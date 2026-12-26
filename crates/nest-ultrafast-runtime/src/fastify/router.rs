//! find-my-way 9.10's matching with the options Nest leaves at their defaults
//! (`caseSensitive`, no `ignoreTrailingSlash` or `ignoreDuplicateSlashes`,
//! `maxParamLength` 100), for paths made of literal segments and whole-segment `:name`
//! parameters. The radix tree there tries the literal text first, then the parameter,
//! and goes back to the last untried parameter when a branch ends: for such paths, the
//! tree of segments below visits the same routes in the same order.

use crate::js::{JsString, uri};

/// `maxParamLength`, in UTF-16 units of the decoded value.
const MAX_PARAM_LENGTH: usize = 100;

/// The routes of an application, one tree per method.
#[derive(Default)]
pub struct Router {
    trees: Vec<(String, Node)>,
}

#[derive(Default)]
struct Node {
    /// Literal segments as a sanitized path has them.
    literals: Vec<(Vec<u16>, Node)>,
    param: Option<Box<Node>>,
    /// The route that ends here, and its parameter names in path order.
    route: Option<(usize, Vec<String>)>,
}

/// What the router says about a request.
#[derive(Debug, PartialEq, Eq)]
pub enum Found {
    Route(Matched),
    None,
    /// The path does not decode (`FST_ERR_BAD_URL`).
    BadUrl,
    /// No route matches and a parameter was too long for one
    /// (`FST_ERR_MAX_PARAM_LENGTH`): the path as far as it was decoded.
    ParamTooLong(String),
}

#[derive(Debug, PartialEq, Eq)]
pub struct Matched {
    /// The index the route was registered with.
    pub index: usize,
    /// `request.params`, in path order.
    pub params: Vec<(String, JsString)>,
    /// What follows the path's `?`, as it came.
    pub query: JsString,
}

impl Router {
    /// `router.on(method, path, ...)`. The build refuses two routes of one pattern, for
    /// which find-my-way throws.
    pub fn on(&mut self, method: &str, path: &str, index: usize) {
        let at = match self.trees.iter().position(|(name, _)| name == method) {
            Some(at) => at,
            None => {
                self.trees.push((method.to_owned(), Node::default()));
                self.trees.len() - 1
            }
        };
        let mut node = &mut self.trees[at].1;
        let mut names = Vec::new();
        for segment in path.strip_prefix('/').unwrap_or(path).split('/') {
            node = match segment.strip_prefix(':') {
                Some(name) => {
                    names.push(name.to_owned());
                    node.param.get_or_insert_default()
                }
                None => {
                    let text = JsString::from(segment.replace('%', "%25").as_str());
                    let units = text.units();
                    let found = node.literals.iter().position(|(l, _)| l == units);
                    let at = found.unwrap_or_else(|| {
                        node.literals.push((units.to_vec(), Node::default()));
                        node.literals.len() - 1
                    });
                    &mut node.literals[at].1
                }
            };
        }
        node.route = Some((index, names));
    }

    /// `router.find(method, url)`, and for a request without a route the not-found
    /// router, which decodes the path of any method.
    pub fn find(&self, method: &str, url: &str) -> Found {
        // `OPTIONS *`: a path no route has.
        if url == "*" {
            return Found::None;
        }
        if !url.starts_with('/') {
            return Found::BadUrl;
        }
        let Some(sanitized) = sanitize(url) else {
            return Found::BadUrl;
        };
        let Some((_, tree)) = self.trees.iter().find(|(name, _)| name == method) else {
            return Found::None;
        };
        let segments: Vec<&[u16]> = sanitized.path.units()[1..]
            .split(|unit| *unit == u16::from(b'/'))
            .collect();
        let mut walk = Walk {
            decode: sanitized.decode_params,
            params: Vec::new(),
            too_long: false,
        };
        match walk.descend(tree, &segments) {
            Some((index, names)) => Found::Route(Matched {
                index: *index,
                params: names.iter().cloned().zip(walk.params).collect(),
                query: sanitized.query,
            }),
            None if walk.too_long => Found::ParamTooLong(sanitized.path.to_string_lossy()),
            None => Found::None,
        }
    }
}

struct Walk {
    decode: bool,
    params: Vec<JsString>,
    too_long: bool,
}

impl Walk {
    fn descend<'n>(
        &mut self,
        node: &'n Node,
        segments: &[&[u16]],
    ) -> Option<&'n (usize, Vec<String>)> {
        let Some((segment, rest)) = segments.split_first() else {
            return node.route.as_ref();
        };
        if let Some((_, next)) = node.literals.iter().find(|(l, _)| l == segment)
            && let Some(found) = self.descend(next, rest)
        {
            return Some(found);
        }
        let next = node.param.as_deref()?;
        let value = if self.decode {
            decode_reserved(segment)
        } else {
            JsString::from_units(segment.to_vec())
        };
        if value.units().len() > MAX_PARAM_LENGTH {
            self.too_long = true;
            return None;
        }
        self.params.push(value);
        let found = self.descend(next, rest);
        if found.is_none() {
            self.params.pop();
        }
        found
    }
}

/// `safeDecodeURI()`'s result.
struct Sanitized {
    /// Decoded, but for the escapes of `# $ % & + , / : ; = ? @`.
    path: JsString,
    query: JsString,
    /// Whether the path still has such escapes.
    decode_params: bool,
}

/// `safeDecodeURI(url)`: the path up to the first `?` or `#`; `None` where `decodeURI()`
/// throws.
fn sanitize(url: &str) -> Option<Sanitized> {
    let end = url.find(['?', '#']).unwrap_or(url.len());
    let (path, rest) = url.split_at(end);
    let query = JsString::from(rest.get(1..).unwrap_or(""));
    let units = JsString::from(path);
    if !path.contains('%') {
        return Some(Sanitized {
            path: units,
            query,
            decode_params: false,
        });
    }
    let (mut out, mut plain, mut decode_params) = (Vec::new(), Vec::new(), false);
    let units = units.units();
    let mut i = 0;
    // Everything but the reserved escapes goes through `decodeURI()`, which cannot join
    // bytes across one.
    while i < units.len() {
        if reserved(&units[i..]).is_some() {
            out.extend_from_slice(
                uri::decode_uri_component(&JsString::from_units(std::mem::take(&mut plain)))?
                    .units(),
            );
            out.extend_from_slice(&units[i..i + 3]);
            decode_params = true;
            i += 3;
        } else {
            plain.push(units[i]);
            i += 1;
        }
    }
    out.extend_from_slice(uri::decode_uri_component(&JsString::from_units(plain))?.units());
    Some(Sanitized {
        path: JsString::from_units(out),
        query,
        decode_params,
    })
}

/// The character of a `%XX` escape at the start of `units` that `decodeURI()` leaves
/// (`# $ & + , / : ; = ? @`), or `%` itself.
fn reserved(units: &[u16]) -> Option<u16> {
    let [percent, high, low, ..] = units else {
        return None;
    };
    if *percent != u16::from(b'%') {
        return None;
    }
    let byte = uri::hex_digit(*high)? << 4 | uri::hex_digit(*low)?;
    b"#$%&+,/:;=?@".contains(&byte).then(|| u16::from(byte))
}

/// `safeDecodeURIComponent(param)`: the escapes [`sanitize`] left.
fn decode_reserved(segment: &[u16]) -> JsString {
    let mut out = Vec::with_capacity(segment.len());
    let mut i = 0;
    while i < segment.len() {
        match reserved(&segment[i..]) {
            Some(unit) => {
                out.push(unit);
                i += 3;
            }
            None => {
                out.push(segment[i]);
                i += 1;
            }
        }
    }
    JsString::from_units(out)
}
