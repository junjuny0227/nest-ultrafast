//! `FastifyAdapter.reply()` and Fastify's `reply.send()`: the content type of each kind of
//! value, the length, and what a `HEAD` request gets.

use crate::{
    exception::{Thrown, caught_error},
    express::{Outgoing, RequestHead},
    js::{JsString, Value, json, node},
    middleware::status_text,
};

const JSON: &str = "application/json; charset=utf-8";
const HTML: &str = "text/html; charset=utf-8";
const PLAIN: &str = "text/plain; charset=utf-8";
const OCTET: &str = "application/octet-stream";

/// `reply.header(name, value)`: names lower-cased, a namesake replaced in its place, but
/// each `set-cookie` a line of its own.
fn set(headers: &mut Vec<(String, String)>, name: &str, value: String) {
    let name = name.to_ascii_lowercase();
    match headers.iter_mut().find(|(n, _)| *n == name) {
        Some(slot) if name != "set-cookie" => slot.1 = value,
        _ => headers.push((name, value)),
    }
}

/// `FastifyAdapter.reply(reply, value, status)`; `preset` are the headers set before
/// (never a `Content-Type`: the build refuses those). An error is what Fastify hands to
/// Nest's error handler instead.
pub(super) fn send(
    request: &RequestHead,
    status: u16,
    preset: &[(String, String)],
    value: &Value,
) -> Result<Outgoing, Thrown> {
    let mut headers = Vec::new();
    for (name, value) in preset {
        set(&mut headers, name, value.clone());
    }
    let payload = match value {
        // Nest sends a 205 without a body.
        _ if status == 205 => None,
        Value::Undefined => None,
        Value::String(text) => Some((PLAIN, text.to_utf8())),
        other => {
            if caught_error(other).is_some() {
                return Err(Thrown::unsupported(
                    "a handler that returns an `Error` on Fastify".to_owned(),
                ));
            }
            match node::bytes_of(other) {
                Some(bytes) => Some((OCTET, bytes)),
                None => {
                    let text = json::stringify(other).map_err(Thrown::from)?;
                    Some((JSON, text.map(|text| text.to_utf8()).unwrap_or_default()))
                }
            }
        }
    };
    Ok(finish(request, status, headers, payload))
}

/// `reply.view()`'s `reply.send(html)`: Nest's own reply, which empties a 205, has no part
/// in it.
pub(super) fn html(
    request: &RequestHead,
    status: u16,
    preset: &[(String, String)],
    html: JsString,
) -> Outgoing {
    let mut headers = Vec::new();
    for (name, value) in preset {
        set(&mut headers, name, value.clone());
    }
    finish(request, status, headers, Some((HTML, html.to_utf8())))
}

/// `onSendEnd()`, after the `onSend` hook of the `HEAD` routes Fastify adds (which
/// measures the payload and drops it).
fn finish(
    request: &RequestHead,
    status: u16,
    mut headers: Vec<(String, String)>,
    payload: Option<(&'static str, Vec<u8>)>,
) -> Outgoing {
    let head = request.method == "HEAD";
    let mut body = Vec::new();
    match payload {
        None => {
            if head || !matches!(status, 204 | 304) {
                set(&mut headers, "content-length", "0".to_owned());
            }
        }
        // A 204 has neither a type nor a length; the `HEAD` hook left no payload to see.
        Some(_) if status == 204 && !head => {}
        Some((content_type, bytes)) => {
            set(&mut headers, "content-type", content_type.to_owned());
            set(&mut headers, "content-length", bytes.len().to_string());
            // Node writes no body for these.
            if !head && status != 304 {
                body = bytes;
            }
        }
    }
    Outgoing {
        status,
        headers,
        body,
    }
}

/// The router's errors, which `frameworkErrors` sends before anything of Nest runs:
/// Fastify's own error body.
pub(super) fn framework_error(
    request: &RequestHead,
    status: u16,
    code: &str,
    message: &str,
) -> Outgoing {
    let body = Value::object(vec![
        ("statusCode", Value::Number(f64::from(status))),
        ("code", Value::str(code)),
        ("error", Value::str(status_text(status).unwrap_or_default())),
        ("message", Value::str(message)),
    ]);
    let text = json::stringify(&body)
        .ok()
        .flatten()
        .map(|text| text.to_utf8())
        .unwrap_or_default();
    finish(request, status, Vec::new(), Some((JSON, text)))
}
