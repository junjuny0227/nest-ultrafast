//! The answer to a request for an upgrade: the paths of `WsAdapter`'s `upgrade` listener,
//! then the checks of ws's `WebSocketServer.handleUpgrade()`, in their order.

use base64::{Engine, engine::general_purpose::STANDARD};
use sha1::{Digest, Sha1};

use crate::{
    express::RequestHead,
    js::{JsString, Value, to_number},
};

use super::Releases;

const GUID: &str = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";

/// The head of a request, as Node's `IncomingMessage` has it; `original_url` is `req.url`,
/// the target as it came. The connection's gate read the head already, so it is whole and
/// well-formed but for one thing Node refuses: a space behind the target and no version.
pub(super) fn request(head: &[u8], remote_address: String) -> Option<RequestHead> {
    let mut lines = head
        .split(|&byte| byte == b'\n')
        .map(|line| line.strip_suffix(b"\r").unwrap_or(line));
    let latin1 = |bytes: &[u8]| bytes.iter().map(|&byte| byte as char).collect::<String>();
    let line = lines.next().filter(|line| !line.ends_with(b" "))?;
    let mut words = line
        .split(|&byte| byte == b' ')
        .filter(|word| !word.is_empty())
        .map(latin1);
    let (method, original_url) = (words.next()?, words.next()?);
    let headers = lines
        .filter_map(|line| {
            let colon = line.iter().position(|&byte| byte == b':')?;
            let name = latin1(&line[..colon]).to_ascii_lowercase();
            Some((name, JsString::from_latin1(line[colon + 1..].trim_ascii())))
        })
        .collect();
    Some(RequestHead {
        method,
        original_url,
        headers,
        remote_address: Some(remote_address),
        absolute: None,
    })
}

/// `new URL(request.url, 'ws://' + request.headers.host + '/').pathname`; `None` where the
/// constructor throws.
///
/// The `url` crate is built without Unicode domain names, so a `Host` with other characters
/// than ASCII is an error here, and a name to Node.
pub(super) fn pathname(request: &RequestHead) -> Option<String> {
    let host = request
        .header("host")
        .map_or_else(|| "undefined".to_owned(), |host| host.to_string_lossy());
    let base = url::Url::parse(&format!("ws://{host}/")).ok()?;
    let url = base.join(&request.original_url).ok()?;
    Some(url.path().to_owned())
}

/// `normalizePath()` of `@nestjs/common`.
pub(super) fn normalize_path(path: &str) -> String {
    let mut normalized = "/".to_owned();
    for part in path.split('/').filter(|part| !part.is_empty()) {
        if normalized.len() > 1 {
            normalized.push('/');
        }
        normalized.push_str(part);
    }
    normalized
}

/// What ws writes when it takes the request.
#[derive(Debug)]
pub(super) struct Accepted {
    pub(super) head: String,
    /// `client.protocol`
    pub(super) protocol: String,
}

/// `Err`: the answer after which the connection is closed.
pub(super) fn accept(request: &RequestHead, releases: Releases) -> Result<Accepted, String> {
    let header = |name| {
        request
            .header(name)
            .map(|value: JsString| value.to_string_lossy())
    };
    if request.method != "GET" {
        let allow = if releases.allow_on_405 {
            "Allow: GET\r\n"
        } else {
            ""
        };
        return Err(refusal(405, "Invalid HTTP method", allow));
    }
    if !header("upgrade").is_some_and(|value| value.eq_ignore_ascii_case("websocket")) {
        return Err(refusal(400, "Invalid Upgrade header", ""));
    }
    let Some(key) = header("sec-websocket-key").filter(|key| is_key(key)) else {
        let message = "Missing or invalid Sec-WebSocket-Key header";
        return Err(refusal(400, message, ""));
    };
    let version = request.header("sec-websocket-version");
    if !version.is_some_and(|version| is_version(version, releases)) {
        let message = "Missing or invalid Sec-WebSocket-Version header";
        let versions = "Sec-WebSocket-Version: 13, 8\r\n";
        return Err(refusal(400, message, versions));
    }
    let protocol = match header("sec-websocket-protocol") {
        None => String::new(),
        Some(protocols) => first_subprotocol(&protocols)
            .ok_or_else(|| refusal(400, "Invalid Sec-WebSocket-Protocol header", ""))?
            .to_owned(),
    };
    let digest = STANDARD.encode(Sha1::digest(format!("{key}{GUID}")));
    let mut head = format!(
        "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {digest}\r\n"
    );
    if !protocol.is_empty() {
        head.push_str(&format!("Sec-WebSocket-Protocol: {protocol}\r\n"));
    }
    head.push_str("\r\n");
    Ok(Accepted { head, protocol })
}

/// ws's `abortHandshake()`.
pub(super) fn refusal(status: u16, message: &str, headers: &str) -> String {
    format!(
        "HTTP/1.1 {status} {}\r\nConnection: close\r\nContent-Type: text/html\r\nContent-Length: {}\r\n{headers}\r\n{message}",
        reason(status),
        message.len()
    )
}

/// The adapter's answer to a request whose URL is none.
pub(super) fn bad_url(releases: Releases) -> &'static str {
    if releases.clean_refusals {
        "HTTP/1.1 400 Bad Request\r\nConnection: close\r\nContent-Length: 0\r\n\r\n"
    } else {
        "HTTP/1.1 400\r\nInvalid URL"
    }
}

fn reason(status: u16) -> &'static str {
    match status {
        400 => "Bad Request",
        405 => "Method Not Allowed",
        503 => "Service Unavailable",
        _ => unreachable!("ws refuses with no other status"),
    }
}

/// `/^[+/0-9A-Za-z]{22}==$/`
fn is_key(key: &str) -> bool {
    key.strip_suffix("==").is_some_and(|key| {
        key.len() == 22
            && key
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'/'))
    })
}

fn is_version(version: JsString, releases: Releases) -> bool {
    if releases.exact_version {
        return matches!(&*version.to_string_lossy(), "13" | "8");
    }
    matches!(to_number(&Value::String(version)), Ok(Value::Number(version)) if version == 13.0 || version == 8.0)
}

/// `subprotocol.parse()`, whose first name the server chooses; `None` where it throws.
fn first_subprotocol(header: &str) -> Option<&str> {
    let mut names: Vec<&str> = Vec::new();
    for (index, part) in header.split(',').enumerate() {
        // White space may stand around a name, but not first in the header, nor last.
        let name = part.trim_start_matches([' ', '\t']);
        if index == 0 && name.len() < part.len() {
            return None;
        }
        let end = name.trim_end_matches([' ', '\t']);
        if end.is_empty() || !end.bytes().all(crate::wire::is_token) || names.contains(&end) {
            return None;
        }
        names.push(end);
    }
    let last = header.ends_with([' ', '\t']);
    names.first().copied().filter(|_| !last)
}

#[cfg(test)]
mod tests {
    use super::normalize_path;

    #[test]
    fn paths_are_normalized_as_nest_does() {
        for (path, expected) in [
            ("", "/"),
            ("/", "/"),
            ("ws", "/ws"),
            ("/ws/", "/ws"),
            ("//a//b//", "/a/b"),
        ] {
            assert_eq!(normalize_path(path), expected, "{path:?}");
        }
    }
}
