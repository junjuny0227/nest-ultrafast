//! Express's application settings (`app.set(name, value)`, `app.enable(name)`,
//! `app.disable(name)`, also on `app.getHttpAdapter().getInstance()`) that change what a
//! request sees or gets: `trust proxy` (proxy-addr 2.0.8 over ipaddr.js 1.9.1 and
//! forwarded 0.2.0: `req.ip`, `req.ips`, `req.protocol`, `req.secure`, `req.hostname`),
//! `x-powered-by`, `etag` and `query parser` (Express 5.3's `compileTrust`,
//! `compileETag` and `compileQueryParser`). Express reads them on every request, so they
//! are process-wide, as the one application of the binary has them.

use std::{
    net::{Ipv4Addr, Ipv6Addr},
    sync::{PoisonError, RwLock},
};

use crate::{
    Thrown,
    express::RequestHead,
    js::{JsString, Value},
};

/// A setting the bootstrap's code may set, as the LIR names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Setting {
    TrustProxy,
    XPoweredBy,
    Etag,
    QueryParser,
}

/// The `etag` setting's generator.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Etag {
    Weak,
    Strong,
    Off,
}

/// The `trust proxy fn` Express compiles from the setting: whether the address at hop
/// `i` (0 = the socket) is trusted.
#[derive(Clone, Debug, PartialEq)]
pub enum Trust {
    /// `true`
    All,
    /// A hop count: `i < hops`.
    Hops(f64),
    /// proxy-addr's `compile()` of an address list: nothing trusted when empty.
    Subnets(Vec<(Ip, u32)>),
}

#[derive(Clone, Debug, PartialEq)]
struct Settings {
    x_powered_by: bool,
    trust: Trust,
    etag: Etag,
    /// `query parser`: `simple` (Node's `querystring`), or none (`req.query` is `{}`).
    query: bool,
}

const DEFAULTS: Settings = Settings {
    x_powered_by: true,
    trust: Trust::Subnets(Vec::new()),
    etag: Etag::Weak,
    query: true,
};

static SETTINGS: RwLock<Settings> = RwLock::new(DEFAULTS);

fn read<T>(f: impl FnOnce(&Settings) -> T) -> T {
    f(&SETTINGS.read().unwrap_or_else(PoisonError::into_inner))
}

/// `app.set(setting, value)`: what Express compiles, or why it is not reproduced (a
/// value Express itself throws for: the start fails in both).
pub fn set(setting: Setting, value: &Value) -> Result<(), Thrown> {
    let refuse = |what: String| Err(Thrown::unsupported(what));
    if value.as_function().is_some() {
        return refuse(format!(
            "a function as the Express setting `{}`",
            setting_name(setting)
        ));
    }
    let mut settings = SETTINGS.write().unwrap_or_else(PoisonError::into_inner);
    match setting {
        Setting::XPoweredBy => settings.x_powered_by = value.truthy(),
        Setting::TrustProxy => {
            settings.trust = compile_trust(value).map_err(Thrown::unsupported)?
        }
        Setting::Etag => {
            settings.etag = match value {
                Value::Bool(true) => Etag::Weak,
                Value::Bool(false) => Etag::Off,
                Value::String(s) if s.eq_str("weak") => Etag::Weak,
                Value::String(s) if s.eq_str("strong") => Etag::Strong,
                other => {
                    return refuse(format!(
                        "the `etag` setting {}: Express throws `TypeError: unknown value for etag function`",
                        shown(other)
                    ));
                }
            }
        }
        Setting::QueryParser => {
            settings.query = match value {
                Value::Bool(true) => true,
                Value::Bool(false) => false,
                Value::String(s) if s.eq_str("simple") => true,
                Value::String(s) if s.eq_str("extended") => {
                    return refuse(
                        "the `query parser` setting 'extended' (qs's nested objects and arrays in `req.query`)"
                            .to_owned(),
                    );
                }
                other => {
                    return refuse(format!(
                        "the `query parser` setting {}: Express throws `TypeError: unknown value for query parser function`",
                        shown(other)
                    ));
                }
            }
        }
    }
    Ok(())
}

fn setting_name(setting: Setting) -> &'static str {
    match setting {
        Setting::TrustProxy => "trust proxy",
        Setting::XPoweredBy => "x-powered-by",
        Setting::Etag => "etag",
        Setting::QueryParser => "query parser",
    }
}

fn shown(value: &Value) -> String {
    match value.to_js_string() {
        Ok(text) => format!("`{}`", text.to_string_lossy()),
        Err(_) => "of this kind".to_owned(),
    }
}

/// Whether Express sets `X-Powered-By: Express` (`expressInit`).
pub fn x_powered_by() -> bool {
    read(|s| s.x_powered_by)
}

thread_local! {
    /// The request the application's middleware (`app.use()`) changed the response of,
    /// while this thread handles it: every reply then starts from its headers.
    static BASE: std::cell::RefCell<Option<std::sync::Arc<crate::request::Request>>> =
        const { std::cell::RefCell::new(None) };
}

/// While it lives, replies of this thread start from the headers of `request`'s
/// response (what the application's middleware set or removed); the previous scope
/// comes back when it is dropped.
pub(crate) struct BaseScope(Option<std::sync::Arc<crate::request::Request>>);

impl Drop for BaseScope {
    fn drop(&mut self) {
        let previous = self.0.take();
        BASE.with(|base| *base.borrow_mut() = previous);
    }
}

pub(crate) fn base_scope(request: Option<std::sync::Arc<crate::request::Request>>) -> BaseScope {
    BaseScope(BASE.with(|base| std::mem::replace(&mut *base.borrow_mut(), request)))
}

/// The headers a response has before any route or Nest handler answers it: what
/// `expressInit` sets, as the application's middleware left them (see [`base_scope`]).
pub fn init_headers() -> Vec<(String, String)> {
    if let Some(request) = BASE.with(|base| base.borrow().clone()) {
        return request.out().lines();
    }
    express_init_headers()
}

/// The headers `expressInit` sets on every response: `X-Powered-By`, unless disabled.
pub fn express_init_headers() -> Vec<(String, String)> {
    if x_powered_by() {
        vec![("X-Powered-By".to_owned(), "Express".to_owned())]
    } else {
        Vec::new()
    }
}

/// The `etag` setting.
pub fn etag() -> Etag {
    read(|s| s.etag)
}

/// Whether `req.query` is parsed (`query parser` not `false`).
pub fn query_parser() -> bool {
    read(|s| s.query)
}

/// Express's `compileTrust(value)`.
fn compile_trust(value: &Value) -> Result<Trust, String> {
    match value {
        Value::Bool(true) => Ok(Trust::All),
        Value::Number(hops) => Ok(Trust::Hops(*hops)),
        // `val.split(',').map(v => v.trim())`
        Value::String(text) => {
            let list: Vec<String> = text
                .to_string_lossy()
                .split(',')
                .map(|item| js_trim(item).to_owned())
                .collect();
            compile_list(list)
        }
        Value::Array(items) => {
            let mut list = Vec::new();
            for item in items.borrow().iter() {
                match item {
                    Value::String(text) => list.push(text.to_string_lossy()),
                    _ => {
                        return Err(
                            "a `trust proxy` list with an entry that is no string (proxy-addr throws a TypeError)"
                                .to_owned(),
                        );
                    }
                }
            }
            compile_list(list)
        }
        // `proxyaddr.compile(val || [])`
        other if !other.truthy() => Ok(Trust::Subnets(Vec::new())),
        _ => Err(
            "a `trust proxy` value proxy-addr refuses (`TypeError: unsupported trust argument`)"
                .to_owned(),
        ),
    }
}

/// proxy-addr's `compile(list)`: the named ranges expanded, each entry parsed.
fn compile_list(list: Vec<String>) -> Result<Trust, String> {
    let mut subnets = Vec::new();
    for entry in list {
        let expanded: &[&str] = match entry.as_str() {
            "linklocal" => &["169.254.0.0/16", "fe80::/10"],
            "loopback" => &["127.0.0.1/8", "::1/128"],
            "uniquelocal" => &["10.0.0.0/8", "172.16.0.0/12", "192.168.0.0/16", "fc00::/7"],
            _ => {
                subnets.push(notation(&entry)?);
                continue;
            }
        };
        for note in expanded {
            subnets.push(notation(note)?);
        }
    }
    Ok(Trust::Subnets(subnets))
}

/// proxy-addr's `parseipNotation(note)`; the error is the TypeError it throws.
fn notation(note: &str) -> Result<(Ip, u32), String> {
    let at = note.rfind('/');
    let address = at.map_or(note, |at| &note[..at]);
    let Some(mut ip) = parse_ip(address) else {
        return Err(format!(
            "a `trust proxy` address that proxy-addr refuses (`TypeError: invalid IP address: {address}`, which fails Nest's start too)"
        ));
    };
    if at.is_none()
        && let Ip::V6(v6) = ip
        && let Some(v4) = mapped(v6)
    {
        ip = Ip::V4(v4);
    }
    let max = match ip {
        Ip::V4(_) => 32,
        Ip::V6(_) => 128,
    };
    let range: Option<f64> = match at.map(|at| &note[at + 1..]) {
        None => Some(f64::from(max)),
        Some(range) if !range.is_empty() && range.bytes().all(|b| b.is_ascii_digit()) => {
            Some(crate::js::number::from_js_string(&JsString::from(range)))
        }
        Some(range) => match (ip, parse_ip(range)) {
            (Ip::V4(_), Some(Ip::V4(mask))) => mask_length(mask).map(f64::from),
            _ => None,
        },
    };
    // `range <= 0 || range > max` (`null <= 0` is true).
    match range {
        Some(range) if range > 0.0 && range <= f64::from(max) => Ok((ip, range as u32)),
        _ => Err(format!(
            "a `trust proxy` range that proxy-addr refuses (`TypeError: invalid range on address: {note}`, which fails Nest's start too)"
        )),
    }
}

/// ipaddr.js's `prefixLengthFromSubnetMask()` of an IPv4 mask.
fn mask_length(mask: Ipv4Addr) -> Option<u32> {
    let mut cidr = 0;
    let mut stop = false;
    for &octet in mask.octets().iter().rev() {
        let zeros = match octet {
            0 => 8,
            128 => 7,
            192 => 6,
            224 => 5,
            240 => 4,
            248 => 3,
            252 => 2,
            254 => 1,
            255 => 0,
            _ => return None,
        };
        if stop && zeros != 0 {
            return None;
        }
        if zeros != 8 {
            stop = true;
        }
        cidr += zeros;
    }
    Some(32 - cidr)
}

/// An address as ipaddr.js parses it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ip {
    V4(Ipv4Addr),
    V6(Ipv6Addr),
}

/// The IPv4 address of an IPv4-mapped IPv6 address (`::ffff:a.b.c.d`).
fn mapped(ip: Ipv6Addr) -> Option<Ipv4Addr> {
    let s = ip.segments();
    (s[..6] == [0, 0, 0, 0, 0, 0xffff]).then(|| {
        let [a, b] = s[6].to_be_bytes();
        let [c, d] = s[7].to_be_bytes();
        Ipv4Addr::new(a, b, c, d)
    })
}

/// `ipaddr.isValid(text) ? ipaddr.parse(text) : null` (ipaddr.js 1.9.1).
pub fn parse_ip(text: &str) -> Option<Ip> {
    if text.contains(':')
        && let Some(v6) = parse_v6(text)
    {
        return Some(Ip::V6(v6));
    }
    parse_v4(text).map(Ip::V4)
}

/// `(0?\d+|0x[a-f0-9]+)` (case-insensitive) read by `parseIntAuto`; `None` when the
/// part does not match.
fn v4_part(part: &str) -> Option<f64> {
    let bytes = part.as_bytes();
    let hex = bytes.len() > 2 && bytes[0] == b'0' && (bytes[1] | 0x20) == b'x';
    if hex {
        if !bytes[2..].iter().all(u8::is_ascii_hexdigit) {
            return None;
        }
    } else if bytes.is_empty() || !bytes.iter().all(u8::is_ascii_digit) {
        return None;
    }
    // `parseIntAuto`: a leading `0` not followed by `x` is octal (`parseInt(s, 8)`, which
    // stops at the first digit above 7), else `parseInt(s)` (hex for `0x`, `0X` octal).
    if bytes[0] == b'0' && bytes.get(1) != Some(&b'x') {
        let octal: Vec<u8> = bytes
            .iter()
            .copied()
            .take_while(|b| (b'0'..=b'7').contains(b))
            .collect();
        if octal.is_empty() {
            return Some(f64::NAN);
        }
        return Some(
            octal
                .iter()
                .fold(0.0, |n, &d| n * 8.0 + f64::from(d - b'0')),
        );
    }
    if hex {
        return Some(bytes[2..].iter().fold(0.0, |n, &d| {
            n * 16.0 + f64::from((d as char).to_digit(16).unwrap_or(0))
        }));
    }
    Some(
        bytes
            .iter()
            .fold(0.0, |n, &d| n * 10.0 + f64::from(d - b'0')),
    )
}

fn parse_v4(text: &str) -> Option<Ipv4Addr> {
    let parts: Vec<&str> = text.split('.').collect();
    let octets: Vec<f64> = match parts.len() {
        4 => parts.iter().map(|p| v4_part(p)).collect::<Option<_>>()?,
        1 => {
            let value = v4_part(parts[0])?;
            if !(0.0..=f64::from(u32::MAX)).contains(&value) {
                return None;
            }
            let value = value as u32;
            return Some(Ipv4Addr::from(value));
        }
        _ => return None,
    };
    // The constructor: every octet 0 to 255 (`NaN` fails).
    if octets.iter().any(|o| !(0.0..=255.0).contains(o)) {
        return None;
    }
    Some(Ipv4Addr::new(
        octets[0] as u8,
        octets[1] as u8,
        octets[2] as u8,
        octets[3] as u8,
    ))
}

/// ipaddr.js's `IPv6.parser`: the `native` and `transitional` forms (with a zone
/// index, which matching ignores), expanded by `expandIPv6`.
fn parse_v6(text: &str) -> Option<Ipv6Addr> {
    let lower = text.to_ascii_lowercase();
    let (body, zone) = match lower.find('%') {
        Some(at) => (&lower[..at], &lower[at..]),
        None => (lower.as_str(), ""),
    };
    if !zone.is_empty() && (zone.len() < 2 || !zone[1..].bytes().all(|b| b.is_ascii_alphanumeric()))
    {
        return None;
    }
    let is_hex_run = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_hexdigit());
    if native_shape(body) {
        return expand(body, 8)
            .and_then(|parts| <[u16; 8]>::try_from(parts).ok())
            .map(Ipv6Addr::from);
    }
    // transitional: `^((?:ipv6Part)|(?:::)(?:ipv6Part)?)` + four IPv4 parts + zone.
    let at = body.rfind(':')?;
    let (head, v4) = (&body[..=at], &body[at + 1..]);
    let octets: Vec<&str> = v4.split('.').collect();
    if octets.len() != 4 || octets.iter().any(|o| v4_part(o).is_none()) {
        return None;
    }
    let head_ok = head == "::" || {
        let start = head.strip_prefix("::").unwrap_or(head);
        !start.starts_with(':')
            && start
                .split_inclusive(':')
                .all(|seg| is_hex_run(seg.trim_end_matches(':')) || seg == ":")
            && !start.is_empty()
    };
    if !head_ok {
        return None;
    }
    let mut parts = expand(&head[..head.len() - 1], 6)?;
    // `parseInt(match[k])`: decimal, or hex after `0x`.
    let mut values = Vec::new();
    for octet in octets {
        let value =
            if octet.len() > 2 && octet.starts_with('0') && (octet.as_bytes()[1] | 0x20) == b'x' {
                v4_hex(&octet[2..])
            } else {
                octet
                    .bytes()
                    .fold(0.0, |n, d| n * 10.0 + f64::from(d - b'0'))
            };
        if !(0.0..=255.0).contains(&value) {
            return None;
        }
        values.push(value as u16);
    }
    parts.push(values[0] << 8 | values[1]);
    parts.push(values[2] << 8 | values[3]);
    let parts: [u16; 8] = parts.try_into().ok()?;
    Some(parts.into())
}

/// Whether `body` (lower case, without its zone index) matches ipaddr.js's `native`
/// expression `^(::)?((?:[0-9a-f]+::?)+)?([0-9a-f]+)?(::)?$`: hex runs separated by one
/// or two colons, after an optional `::`, with up to four colons at the end.
fn native_shape(body: &str) -> bool {
    let rest = body.strip_prefix("::").unwrap_or(body);
    if rest.is_empty() || rest == "::" {
        return true;
    }
    let bytes = rest.as_bytes();
    let mut i = 0;
    loop {
        let start = i;
        while i < bytes.len() && bytes[i].is_ascii_hexdigit() {
            i += 1;
        }
        if i == start {
            return false;
        }
        if i == bytes.len() {
            return true;
        }
        let colons = i;
        while i < bytes.len() && bytes[i] == b':' {
            i += 1;
        }
        let run = i - colons;
        if i == bytes.len() {
            return (1..=4).contains(&run);
        }
        if !(1..=2).contains(&run) {
            return false;
        }
    }
}

fn v4_hex(digits: &str) -> f64 {
    digits.bytes().fold(0.0, |n, d| {
        n * 16.0 + f64::from((d as char).to_digit(16).unwrap_or(0))
    })
}

/// ipaddr.js's `expandIPv6(string, parts)`, then the constructor's checks: `parts`
/// numbers of 16 bits.
fn expand(text: &str, count: usize) -> Option<Vec<u16>> {
    if text.find("::") != text.rfind("::") {
        return None;
    }
    let mut colons = text.matches(':').count() as isize;
    if text.starts_with("::") {
        colons -= 1;
    }
    if text.ends_with("::") {
        colons -= 1;
    }
    if colons > count as isize {
        return None;
    }
    let mut replacement = ":".to_owned();
    for _ in 0..(count as isize - colons) {
        replacement.push_str("0:");
    }
    let mut string = text.replacen("::", &replacement, 1);
    if string.starts_with(':') {
        string.remove(0);
    }
    if string.ends_with(':') {
        string.pop();
    }
    let mut parts = Vec::new();
    for part in string.split(':') {
        // `parseInt(part, 16)`: `NaN` for an empty part fails the constructor.
        let digits: String = part.chars().take_while(char::is_ascii_hexdigit).collect();
        if digits.is_empty() {
            return None;
        }
        let value = digits.chars().try_fold(0u64, |n, d| {
            let n = n * 16 + u64::from(d.to_digit(16).unwrap_or(0));
            (n <= 0xffff).then_some(n)
        })?;
        parts.push(value as u16);
    }
    (parts.len() == count).then_some(parts)
}

impl Trust {
    /// The compiled function: `trust(addr, i)`.
    fn trusts(&self, address: &str, hop: usize) -> bool {
        match self {
            Trust::All => true,
            Trust::Hops(hops) => (hop as f64) < *hops,
            Trust::Subnets(subnets) => !subnets.is_empty() && trust_subnets(subnets, address),
        }
    }
}

/// proxy-addr's `trustMulti`/`trustSingle` (one subnet is the same test).
fn trust_subnets(subnets: &[(Ip, u32)], address: &str) -> bool {
    let Some(mut ip) = parse_ip(address) else {
        return false;
    };
    if let Ip::V6(v6) = ip
        && let Some(v4) = mapped(v6)
    {
        ip = Ip::V4(v4);
    }
    for &(subnet, range) in subnets {
        let trusted = match (ip, subnet) {
            (Ip::V4(_), Ip::V4(_)) => ip,
            (Ip::V6(_), Ip::V6(subnet_ip)) => {
                if mapped(subnet_ip).is_some() {
                    continue;
                }
                ip
            }
            // An IPv6 candidate here is never mapped (canonicalized above).
            (Ip::V6(_), Ip::V4(_)) => continue,
            (Ip::V4(v4), Ip::V6(subnet_ip)) => {
                if !(range >= 96 && mapped(subnet_ip).is_some()) {
                    continue;
                }
                Ip::V6(v4.to_ipv6_mapped())
            }
        };
        if matches(trusted, subnet, range) {
            return true;
        }
    }
    false
}

fn matches(ip: Ip, subnet: Ip, bits: u32) -> bool {
    match (ip, subnet) {
        (Ip::V4(a), Ip::V4(b)) => {
            let shift = 32 - bits.min(32);
            u32::from(a).checked_shr(shift).unwrap_or(0)
                == u32::from(b).checked_shr(shift).unwrap_or(0)
        }
        (Ip::V6(a), Ip::V6(b)) => {
            let shift = 128 - bits.min(128);
            u128::from(a).checked_shr(shift).unwrap_or(0)
                == u128::from(b).checked_shr(shift).unwrap_or(0)
        }
        _ => false,
    }
}

/// forwarded 0.2.0's `parse(header)`: the `X-Forwarded-For` list, closest first.
fn forwarded_list(header: &str) -> Vec<String> {
    let units: Vec<char> = header.chars().collect();
    let mut list = Vec::new();
    let (mut start, mut end) = (units.len(), units.len());
    for i in (0..units.len()).rev() {
        match units[i] {
            ' ' => {
                if start == end {
                    start = i;
                    end = i;
                }
            }
            ',' => {
                if start != end {
                    list.push(units[start..end].iter().collect());
                }
                start = i;
                end = i;
            }
            _ => start = i,
        }
    }
    if start != end {
        list.push(units[start..end].iter().collect());
    }
    list
}

/// proxy-addr's `alladdrs(req, trust)`: the socket address, then the trusted hops of
/// `X-Forwarded-For`, up to and including the first untrusted one.
fn all_addresses(request: &RequestHead, trust: &Trust) -> Vec<String> {
    let header = request
        .header("x-forwarded-for")
        .map(|h| h.to_string_lossy())
        .unwrap_or_default();
    let mut addresses = vec![request.remote_address.clone().unwrap_or_default()];
    addresses.extend(forwarded_list(&header));
    let mut i = 0;
    while i + 1 < addresses.len() {
        if !trust.trusts(&addresses[i], i) {
            addresses.truncate(i + 1);
        }
        i += 1;
    }
    addresses
}

/// `req.ip`
pub fn ip(request: &RequestHead) -> Value {
    let addresses = read(|s| all_addresses(request, &s.trust));
    addresses.last().map_or(Value::Undefined, |a| Value::str(a))
}

/// `req.ips`: the trusted forwarded addresses, the farthest first.
pub fn ips(request: &RequestHead) -> Value {
    let mut addresses = read(|s| all_addresses(request, &s.trust));
    addresses.reverse();
    addresses.pop();
    Value::array(addresses.iter().map(|a| Value::str(a)).collect())
}

fn socket_trusted(request: &RequestHead) -> bool {
    let socket = request.remote_address.clone().unwrap_or_default();
    read(|s| s.trust.trusts(&socket, 0))
}

/// JavaScript's `trim()` over a header value read as Latin-1.
fn js_trim(text: &str) -> &str {
    text.trim_matches(is_js_space)
}

/// JavaScript's WhiteSpace and LineTerminator characters (what `trim()` removes).
fn is_js_space(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\u{b}' | '\u{c}' | '\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200a}'
                | '\u{2028}'
                | '\u{2029}'
                | '\u{202f}'
                | '\u{205f}'
                | '\u{3000}'
                | '\u{feff}'
    )
}

/// `req.protocol`
pub fn protocol(request: &RequestHead) -> String {
    if !socket_trusted(request) {
        return "http".to_owned();
    }
    let header = request
        .header("x-forwarded-proto")
        .map(|h| h.to_string_lossy())
        .filter(|h| !h.is_empty())
        .unwrap_or_else(|| "http".to_owned());
    match header.find(',') {
        Some(at) => js_trim(&header[..at]).to_owned(),
        None => js_trim(&header).to_owned(),
    }
}

/// `req.hostname`
pub fn hostname(request: &RequestHead) -> Value {
    let forwarded = request
        .header("x-forwarded-host")
        .map(|h| h.to_string_lossy())
        .filter(|h| !h.is_empty());
    let host = match forwarded {
        Some(value) if socket_trusted(request) => match value.find(',') {
            Some(at) => value[..at].trim_end_matches(is_js_space).to_owned(),
            None => value,
        },
        _ => request
            .header("host")
            .map(|h| h.to_string_lossy())
            .unwrap_or_default(),
    };
    if host.is_empty() {
        return Value::Undefined;
    }
    let offset = if host.starts_with('[') {
        host.find(']').map_or(0, |at| at + 1)
    } else {
        0
    };
    match host[offset..].find(':') {
        Some(at) => Value::str(&host[..offset + at]),
        None => Value::str(&host),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn trust(value: &str) -> Trust {
        compile_trust(&Value::str(value)).unwrap()
    }

    #[test]
    fn ipaddr_forms() {
        assert_eq!(
            parse_ip("127.0.0.1"),
            Some(Ip::V4(Ipv4Addr::new(127, 0, 0, 1)))
        );
        assert_eq!(
            parse_ip("0x7f.1.0.010"),
            Some(Ip::V4(Ipv4Addr::new(127, 1, 0, 8)))
        );
        assert_eq!(
            parse_ip("2130706433"),
            Some(Ip::V4(Ipv4Addr::new(127, 0, 0, 1)))
        );
        assert_eq!(parse_ip("256.0.0.1"), None);
        assert_eq!(parse_ip("1.2.3"), None);
        assert_eq!(parse_ip("::1"), Some(Ip::V6(Ipv6Addr::LOCALHOST)));
        assert_eq!(parse_ip("::"), Some(Ip::V6(Ipv6Addr::UNSPECIFIED)));
        assert_eq!(
            parse_ip("::ffff:10.0.0.1"),
            Some(Ip::V6(Ipv4Addr::new(10, 0, 0, 1).to_ipv6_mapped()))
        );
        assert_eq!(parse_ip("fe80::1%eth0"), parse_ip("fe80::1"));
        assert_eq!(parse_ip("1::2::3"), None);
        assert_eq!(parse_ip("1:2:3:4:5:6:7:8:"), parse_ip("1:2:3:4:5:6:7:8"));
        assert_eq!(parse_ip("12345::"), None);
        assert_eq!(parse_ip("not-an-ip"), None);
        assert_eq!(parse_ip(""), None);
    }

    #[test]
    fn notation_and_ranges() {
        assert_eq!(notation("10.0.0.0/255.0.0.0"), notation("10.0.0.0/8"));
        assert!(notation("10.0.0.0/0").is_err());
        assert!(notation("10.0.0.0/33").is_err());
        assert!(notation("10.0.0.0/255.0.255.0").is_err());
        assert!(notation("").is_err());
        assert_eq!(
            notation("::ffff:10.0.0.1").unwrap().0,
            Ip::V4(Ipv4Addr::new(10, 0, 0, 1))
        );
    }

    #[test]
    fn trust_lists() {
        let loopback = trust("loopback");
        assert!(loopback.trusts("127.0.0.5", 0));
        assert!(loopback.trusts("::ffff:127.0.0.1", 0));
        assert!(loopback.trusts("::1", 0));
        assert!(!loopback.trusts("10.0.0.1", 0));
        assert!(!loopback.trusts("garbage", 0));
        let list = trust(" 10.0.0.0/8 , 2001:db8::/32");
        assert!(list.trusts("10.1.2.3", 3));
        assert!(list.trusts("2001:db8::9", 1));
        assert!(compile_trust(&Value::str("")).is_err());
        assert_eq!(
            compile_trust(&Value::Bool(false)),
            Ok(Trust::Subnets(Vec::new()))
        );
        assert!(Trust::Hops(1.0).trusts("x", 0) && !Trust::Hops(1.0).trusts("x", 1));
    }

    #[test]
    fn forwarded_header() {
        assert_eq!(
            forwarded_list(" ,10.0.0.1,, 127.0.0.2 ,"),
            vec!["127.0.0.2", "10.0.0.1"]
        );
        assert_eq!(forwarded_list("a, b"), vec!["b", "a"]);
        assert!(forwarded_list("").is_empty());
    }
}
