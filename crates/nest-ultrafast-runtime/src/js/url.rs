//! WHATWG `URL` and `URLSearchParams` as Node 26 has them (`lib/internal/url.js` over
//! ada). Parsing and serialization are the `url` crate's, which implements the same
//! WHATWG URL Standard; `tests/node.rs` compares the two on generated inputs. Hosts that
//! need IDNA (non-ASCII or `xn--` labels: Node maps them with ICU's UTS #46 data) are
//! refused, as are the setters (assigning a property of a `URL`).
//!
//! A `URL` owns its `URLSearchParams` (created with it, so `url.searchParams` is always
//! the same object); the params hold the `URL` weakly and write their serialization back
//! into its query after each change, as Node's update steps do.

use std::sync::{Arc, Weak};

use super::node::NodeObject;
use super::{JsString, Object, Shared, Value, inspect};
use crate::exception::Thrown;

#[derive(Clone, Debug)]
pub struct UrlState {
    url: ::url::Url,
    /// `url.searchParams`: a `URLSearchParams` object.
    params: Value,
}

impl UrlState {
    pub fn href(&self) -> String {
        self.url.as_str().to_owned()
    }
}

#[derive(Clone, Debug, Default)]
pub struct ParamsState {
    list: Vec<(JsString, JsString)>,
    /// The `URL` whose `searchParams` these are.
    url: Option<Weak<Shared<Object>>>,
}

impl ParamsState {
    pub fn len(&self) -> usize {
        self.list.len()
    }

    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    /// The `application/x-www-form-urlencoded` serialization (`params.toString()`).
    pub fn serialize(&self) -> String {
        let mut out = String::new();
        for (i, (name, value)) in self.list.iter().enumerate() {
            if i > 0 {
                out.push('&');
            }
            encode_component(name, &mut out);
            out.push('=');
            encode_component(value, &mut out);
        }
        out
    }
}

/// `encodeStr(s, noEscape, paramHexTable)`: alphanumerics and `*-._` as they are, a
/// space as `+`, every other UTF-8 byte as `%XX`.
fn encode_component(text: &JsString, out: &mut String) {
    for byte in text.to_utf8() {
        match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'*' | b'-' | b'.' | b'_' => {
                out.push(char::from(byte));
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
}

/// `parseParams(qs)` of Node 26: an optional leading `?`, `&`-separated pairs split at
/// the first `=`, each part through `decodeFormComponent`.
fn parse_params(query: &JsString) -> Vec<(JsString, JsString)> {
    let units = query.units();
    let units = units.strip_prefix(&[u16::from(b'?')]).unwrap_or(units);
    units
        .split(|&u| u == u16::from(b'&'))
        .filter(|pair| !pair.is_empty())
        .map(
            |pair| match pair.iter().position(|&u| u == u16::from(b'=')) {
                Some(eq) => (
                    decode_component(&pair[..eq]),
                    decode_component(&pair[eq + 1..]),
                ),
                None => (decode_component(pair), JsString::new()),
            },
        )
        .collect()
}

fn hex_value(unit: u16) -> Option<u16> {
    char::from_u32(u32::from(unit))
        .filter(char::is_ascii_hexdigit)
        .and_then(|c| c.to_digit(16))
        .map(|d| d as u16)
}

/// `decodeFormComponent(s)`: `+` as a space; with a `%HH` in it, `decodeURIComponent`,
/// or where that throws, `querystring.unescapeBuffer(s).toString()` (each other code
/// unit stored as one byte, read back as UTF-8).
fn decode_component(units: &[u16]) -> JsString {
    let percent = u16::from(b'%');
    let replaced: Vec<u16> = units
        .iter()
        .map(|&u| {
            if u == u16::from(b'+') {
                u16::from(b' ')
            } else {
                u
            }
        })
        .collect();
    let has_hex = replaced
        .windows(3)
        .any(|w| w[0] == percent && hex_value(w[1]).is_some() && hex_value(w[2]).is_some());
    let replaced = JsString::from_units(replaced);
    if !has_hex {
        return replaced;
    }
    if let Some(decoded) = super::uri::decode_uri_component(&replaced) {
        return decoded;
    }
    let s = replaced.units();
    let mut out = Vec::with_capacity(s.len());
    let mut index = 0;
    while index < s.len() {
        let mut current = s[index];
        if current == percent && index + 2 < s.len() {
            index += 1;
            current = s[index];
            match hex_value(current) {
                None => {
                    out.push(b'%');
                    continue;
                }
                Some(high) => {
                    index += 1;
                    match hex_value(s[index]) {
                        None => {
                            out.push(b'%');
                            index -= 1;
                        }
                        Some(low) => current = high * 16 + low,
                    }
                }
            }
        }
        out.push(current as u8);
        index += 1;
    }
    JsString::from_utf8_lossy(&out)
}

/// `toUSVString(value)`: `ToString`, lone surrogates replaced by U+FFFD.
fn usv(value: &Value) -> Result<JsString, Thrown> {
    let text = value.to_js_string()?;
    Ok(JsString::from(text.to_string_lossy().as_str()))
}

fn arg(args: &[Value], index: usize) -> Value {
    args.get(index).cloned().unwrap_or(Value::Undefined)
}

enum Parsed {
    Url(::url::Url),
    Invalid,
}

/// Parses `input` against `base` as ada does, or refuses a host that needs IDNA.
fn parse(input: &JsString, base: Option<&JsString>) -> Result<Parsed, Thrown> {
    let plain_ascii = [Some(input), base].into_iter().flatten().all(|text| {
        let text = text.to_string_lossy();
        text.is_ascii() && !text.contains('%') && !text.to_ascii_lowercase().contains("xn--")
    });
    let refuse = || {
        Thrown::unsupported(
            "a URL whose host needs IDNA (non-ASCII or `xn--` labels: Node maps them with ICU's UTS #46 data)".to_owned(),
        )
    };
    let idna = |url: &::url::Url| {
        url.domain().is_some_and(|domain| {
            domain
                .split('.')
                .any(|label| label.len() >= 4 && label[..4].eq_ignore_ascii_case("xn--"))
        })
    };
    let read = |result: Result<::url::Url, ::url::ParseError>| match result {
        // `file:` URLs: the `url` crate drops an empty first path segment
        // (`file://h//x` reads as `file://h/x`), which ada keeps.
        Ok(url) if url.scheme() == "file" => Err(Thrown::unsupported(
            "a `file:` URL (its parsing is not compared with Node's yet)".to_owned(),
        )),
        // The origin of a `blob:` URL is that of the URL in its path.
        Ok(url)
            if url.scheme() == "blob"
                && match ::url::Url::parse(url.path()) {
                    Err(::url::ParseError::IdnaError) => true,
                    Ok(inner) => idna(&inner),
                    Err(_) => false,
                } =>
        {
            Err(refuse())
        }
        Ok(url) => {
            if idna(&url) {
                Err(refuse())
            } else {
                Ok(Parsed::Url(url))
            }
        }
        // A host that fails IDNA: invalid in Node too when the input holds nothing that
        // UTS #46 would map (ASCII only, no percent-encoding, no `xn--` label).
        Err(::url::ParseError::IdnaError) if !plain_ascii => Err(refuse()),
        Err(_) => Ok(Parsed::Invalid),
    };
    let input = input.to_string_lossy();
    match base {
        None => read(::url::Url::parse(&input)),
        Some(base) => match read(::url::Url::parse(&base.to_string_lossy()))? {
            Parsed::Url(base) => read(base.join(&input)),
            Parsed::Invalid => Ok(Parsed::Invalid),
        },
    }
}

/// `new URL(input, base)`
pub fn construct(args: &[Value]) -> Result<Value, Thrown> {
    let input = arg(args, 0).to_js_string()?;
    let base = match arg(args, 1) {
        Value::Undefined => None,
        base => Some(base.to_js_string()?),
    };
    match parse(&input, base.as_ref())? {
        Parsed::Url(url) => Ok(new_url(url)),
        Parsed::Invalid => {
            let shown =
                |text: &JsString| inspect::inspect(&Value::String(text.clone())).to_string_lossy();
            let mut error = Thrown::exact_error("TypeError: Invalid URL")
                .showing("code", "'ERR_INVALID_URL'".to_owned())
                .showing("input", shown(&input));
            if let Some(base) = &base {
                error = error.showing("base", shown(base));
            }
            Err(error)
        }
    }
}

/// `URL.canParse(input, base)`
pub fn can_parse(args: &[Value]) -> Result<Value, Thrown> {
    let input = arg(args, 0).to_js_string()?;
    let base = match arg(args, 1) {
        Value::Undefined => None,
        base => Some(base.to_js_string()?),
    };
    Ok(Value::Bool(matches!(
        parse(&input, base.as_ref())?,
        Parsed::Url(_)
    )))
}

fn new_url(url: ::url::Url) -> Value {
    let query = JsString::from(url.query().unwrap_or(""));
    let value = Value::from_object(Object::node_object(NodeObject::Url(Box::new(UrlState {
        url,
        params: Value::Undefined,
    }))));
    let Value::Object(object) = &value else {
        unreachable!()
    };
    let params = Value::from_object(Object::node_object(NodeObject::Params(Box::new(
        ParamsState {
            list: parse_params(&query),
            url: Some(Arc::downgrade(object)),
        },
    ))));
    if let Some(NodeObject::Url(state)) = object.borrow().node_mut() {
        state.params = params;
    }
    value
}

/// A getter of `URL.prototype`; `None` for any other name.
pub fn url_property(state: &UrlState, name: &str) -> Option<Value> {
    let url = &state.url;
    let text = match name {
        "href" => url.as_str().to_owned(),
        "origin" => url.origin().ascii_serialization(),
        "protocol" => format!("{}:", url.scheme()),
        "username" => url.username().to_owned(),
        "password" => url.password().unwrap_or("").to_owned(),
        "host" => match (url.host_str(), url.port()) {
            (Some(host), Some(port)) => format!("{host}:{port}"),
            (Some(host), None) => host.to_owned(),
            (None, _) => String::new(),
        },
        "hostname" => url.host_str().unwrap_or("").to_owned(),
        "port" => url.port().map(|p| p.to_string()).unwrap_or_default(),
        "pathname" => url.path().to_owned(),
        "search" => match url.query() {
            None | Some("") => String::new(),
            Some(query) => format!("?{query}"),
        },
        "hash" => match url.fragment() {
            None | Some("") => String::new(),
            Some(fragment) => format!("#{fragment}"),
        },
        "searchParams" => return Some(state.params.clone()),
        _ => return None,
    };
    Some(Value::str(&text))
}

/// `url.toString()`, `url.toJSON()`.
pub fn url_method(name: &str, object: &Arc<Shared<Object>>) -> Result<Option<Value>, Thrown> {
    Ok(match name {
        "toString" | "toJSON" => match object.borrow().node() {
            Some(NodeObject::Url(state)) => Some(Value::str(&state.href())),
            _ => None,
        },
        _ => None,
    })
}

/// `new URLSearchParams(init)`
pub fn construct_params(args: &[Value]) -> Result<Value, Thrown> {
    let init = arg(args, 0);
    let list = match &init {
        Value::Undefined => Vec::new(),
        Value::Object(object) => {
            let (copied, plain) = {
                let object = object.borrow();
                let copied = match object.node() {
                    Some(NodeObject::Params(state)) => Some(state.list.clone()),
                    _ => None,
                };
                let plain = (object.is_plain() && !object.has_null_prototype()).then(|| {
                    object
                        .entries()
                        .map(|(k, v)| (k.clone(), v.clone()))
                        .collect::<Vec<(JsString, Value)>>()
                });
                (copied, plain)
            };
            let copied = match (copied, plain) {
                (Some(list), _) => Some(list),
                (None, Some(entries)) => {
                    // `Record<USVString, USVString>`: own enumerable string keys in order; keys
                    // that become equal as USVStrings keep the first place, the last value.
                    let mut list: Vec<(JsString, JsString)> = Vec::new();
                    for (key, value) in entries {
                        let key = JsString::from(key.to_string_lossy().as_str());
                        let value = usv(&value)?;
                        match list.iter_mut().find(|(k, _)| *k == key) {
                            Some(entry) => entry.1 = value,
                            None => list.push((key, value)),
                        }
                    }
                    Some(list)
                }
                (None, None) => None,
            };
            copied.ok_or_else(|| {
                Thrown::unsupported(
                    "`new URLSearchParams()` of an object other than a plain object, an array of pairs or another URLSearchParams".to_owned(),
                )
            })?
        }
        Value::Array(items) => {
            let items: Vec<Value> = items.borrow().clone();
            let mut list = Vec::with_capacity(items.len());
            for pair in items {
                let Value::Array(pair) = pair else {
                    return Err(if pair.is_nullish() || !matches!(pair, Value::Object(_)) {
                        Thrown::error(
                            "TypeError [ERR_INVALID_TUPLE]: Each query pair must be an iterable [name, value] tuple",
                        )
                    } else {
                        Thrown::unsupported(
                            "a query pair of `new URLSearchParams()` that is no array".to_owned(),
                        )
                    });
                };
                let pair: Vec<Value> = pair.borrow().clone();
                if pair.len() != 2 {
                    return Err(Thrown::error(
                        "TypeError [ERR_INVALID_TUPLE]: Each query pair must be an iterable [name, value] tuple",
                    ));
                }
                list.push((usv(&pair[0])?, usv(&pair[1])?));
            }
            list
        }
        Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => {
            parse_params(&usv(&init)?)
        }
        Value::Promise(_) | Value::Observable(_) => {
            return Err(Thrown::unsupported(
                "`new URLSearchParams()` of a promise".to_owned(),
            ));
        }
    };
    Ok(Value::from_object(Object::node_object(NodeObject::Params(
        Box::new(ParamsState { list, url: None }),
    ))))
}

/// The methods of `URLSearchParams.prototype` nest-ultrafast has.
pub fn params_method(
    name: &str,
    object: &Arc<Shared<Object>>,
    args: &[Value],
) -> Result<Option<Value>, Thrown> {
    let missing = |names: &str| {
        Thrown::error(format!(
            "TypeError [ERR_MISSING_ARGS]: The {names} must be specified"
        ))
    };
    // Arguments are converted before the list is touched (`toUSVString`).
    let (name_arg, value_arg) = match name {
        "append" | "set" => {
            if args.len() < 2 {
                return Err(missing("\"name\" and \"value\" arguments"));
            }
            (Some(usv(&args[0])?), Some(usv(&args[1])?))
        }
        "get" | "getAll" | "has" | "delete" => {
            if args.is_empty() {
                return Err(missing("\"name\" argument"));
            }
            let value = match arg(args, 1) {
                Value::Undefined => None,
                value if matches!(name, "has" | "delete") => Some(usv(&value)?),
                _ => None,
            };
            (Some(usv(&args[0])?), value)
        }
        "toString" => (None, None),
        _ => return Ok(None),
    };
    let mut guard = object.borrow();
    let Some(NodeObject::Params(state)) = guard.node_mut() else {
        unreachable!("a URLSearchParams");
    };
    let key = name_arg.unwrap_or_default();
    let result = match name {
        "toString" => return Ok(Some(Value::str(&state.serialize()))),
        "get" => {
            return Ok(Some(
                state
                    .list
                    .iter()
                    .find(|(k, _)| *k == key)
                    .map_or(Value::Null, |(_, v)| Value::String(v.clone())),
            ));
        }
        "getAll" => {
            return Ok(Some(Value::array(
                state
                    .list
                    .iter()
                    .filter(|(k, _)| *k == key)
                    .map(|(_, v)| Value::String(v.clone()))
                    .collect(),
            )));
        }
        "has" => {
            return Ok(Some(Value::Bool(state.list.iter().any(|(k, v)| {
                *k == key && value_arg.as_ref().is_none_or(|value| v == value)
            }))));
        }
        "append" => {
            state.list.push((key, value_arg.unwrap_or_default()));
            Value::Undefined
        }
        "delete" => {
            state
                .list
                .retain(|(k, v)| !(*k == key && value_arg.as_ref().is_none_or(|value| v == value)));
            Value::Undefined
        }
        _ => {
            // `set`: the first pair named `name` gets the value, the others go; else append.
            let value = value_arg.unwrap_or_default();
            let mut found = false;
            state.list.retain_mut(|(k, v)| {
                if *k != key {
                    return true;
                }
                if found {
                    return false;
                }
                found = true;
                *v = value.clone();
                true
            });
            if !found {
                state.list.push((key, value));
            }
            Value::Undefined
        }
    };
    // The update steps: the URL's query becomes the serialization (none when empty).
    let serialized = state.serialize();
    let url = state.url.as_ref().and_then(Weak::upgrade);
    drop(guard);
    if let Some(url) = url
        && let Some(NodeObject::Url(state)) = url.borrow().node_mut()
    {
        state.url.set_query(if serialized.is_empty() {
            None
        } else {
            Some(&serialized)
        });
    }
    Ok(Some(result))
}
