//! socket.io-parser 4.2.7 and 4.2.8: packets of Socket.IO to and from messages of
//! engine.io. What the two releases differ in is [`Releases::strict_payloads`].

use bytes::Bytes;

use super::{
    Releases,
    packet::{Data, Text},
};
use crate::{
    Thrown, Value,
    js::{JsString, Object, json, node, number},
    stack,
};

const RESERVED_EVENTS: [&str; 6] = [
    "connect",
    "connect_error",
    "disconnect",
    "disconnecting",
    "newListener",
    "removeListener",
];
const MAX_ATTACHMENTS: f64 = 10.0;
/// 4.2.8's `maxPayloadElements` and `maxBinaryDepth`.
const MAX_ELEMENTS: usize = 100;
const MAX_DEPTH: usize = 100;

pub(super) fn is_reserved(event: &JsString) -> bool {
    RESERVED_EVENTS.iter().any(|name| event.eq_str(name))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Connect = 0,
    Disconnect = 1,
    Event = 2,
    Ack = 3,
    ConnectError = 4,
    BinaryEvent = 5,
    BinaryAck = 6,
}

#[derive(Clone, Debug)]
pub(super) struct Packet {
    pub(super) kind: Kind,
    pub(super) namespace: JsString,
    /// A client may send any number, also `NaN`.
    pub(super) id: Option<f64>,
    pub(super) data: Option<Value>,
}

/// `Encoder.encode()`: the messages of a packet, its attachments behind it.
pub(super) fn encode(packet: &Packet) -> Result<Vec<Data>, Thrown> {
    let mut kind = packet.kind;
    let mut data = packet.data.clone();
    let mut attachments = Vec::new();
    if matches!(kind, Kind::Event | Kind::Ack)
        && let Some(value) = &packet.data
        && stack::room(|| has_binary(value, false))?
    {
        data = Some(stack::room(|| deconstruct(value, &mut attachments, false))?);
        kind = match kind {
            Kind::Event => Kind::BinaryEvent,
            _ => Kind::BinaryAck,
        };
    }
    let mut text = JsString::from((kind as u8).to_string());
    if kind != packet.kind {
        text.push_str(&format!("{}-", attachments.len()));
    }
    if !packet.namespace.is_empty() && !packet.namespace.eq_str("/") {
        text.push_js(&packet.namespace);
        text.push_str(",");
    }
    if let Some(id) = packet.id {
        text.push_str(&number::to_string(id));
    }
    if let Some(data) = data.filter(|data| !data.is_nullish()) {
        match json::stringify(&data)? {
            Some(json) => text.push_js(&json),
            None => text.push_str("undefined"),
        }
    }
    let mut messages = vec![Data::Text(Text::new(text))];
    messages.extend(attachments.into_iter().map(Data::Binary));
    Ok(messages)
}

/// The value's own `toJSON()`, if it has one; not a `Buffer`'s, which is binary.
fn to_json(value: &Value) -> Option<Result<Value, Thrown>> {
    match value {
        Value::Object(object) => node::to_json(&object.borrow()),
        _ => None,
    }
}

fn entries(value: &Value) -> Vec<(JsString, Value)> {
    match value {
        Value::Object(object) => {
            let object = object.borrow();
            let entries = object.entries();
            entries
                .map(|(key, item)| (key.clone(), item.clone()))
                .collect()
        }
        _ => Vec::new(),
    }
}

fn has_binary(value: &Value, converted: bool) -> Result<bool, Thrown> {
    stack::check()?;
    if let Value::Array(items) = value {
        let items = items.borrow().clone();
        for item in &items {
            if has_binary(item, false)? {
                return Ok(true);
            }
        }
        return Ok(false);
    }
    if !value.is_object() {
        return Ok(false);
    }
    if node::bytes_of(value).is_some() {
        return Ok(true);
    }
    if !converted && let Some(json) = to_json(value) {
        return has_binary(&json?, true);
    }
    for (_, item) in entries(value) {
        if has_binary(&item, false)? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// `_deconstructPacket()`: a copy with a placeholder for each attachment.
fn deconstruct(
    value: &Value,
    attachments: &mut Vec<Bytes>,
    converted: bool,
) -> Result<Value, Thrown> {
    stack::check()?;
    if let Value::Array(items) = value {
        let items = items.borrow().clone();
        let items = items
            .iter()
            .map(|item| deconstruct(item, attachments, false));
        return Ok(Value::array(items.collect::<Result<_, _>>()?));
    }
    if !value.is_object() || value.date_value().is_some() {
        return Ok(value.clone());
    }
    if let Some(bytes) = node::bytes_of(value) {
        let placeholder = Value::object(vec![
            ("_placeholder", Value::Bool(true)),
            ("num", Value::Number(attachments.len() as f64)),
        ]);
        attachments.push(bytes.into());
        return Ok(placeholder);
    }
    if !converted && let Some(json) = to_json(value) {
        return deconstruct(&json?, attachments, true);
    }
    // What the runtime holds without its properties is JSON's to refuse.
    if matches!(value, Value::Object(object) if !object.borrow().own_properties_known()) {
        return Ok(value.clone());
    }
    let mut copy = Object::new();
    for (key, item) in entries(value) {
        copy.set(key, deconstruct(&item, attachments, false)?);
    }
    Ok(Value::from_object(copy))
}

/// The messages of one client to packets. An error ends the connection; nothing says which
/// it was but the port's own tests.
#[derive(Default)]
pub(super) struct Decoder {
    /// A packet whose attachments come, how many it wants, and those that came.
    partial: Option<(Packet, usize, Vec<Value>)>,
}

impl Decoder {
    pub(super) fn add(
        &mut self,
        data: Option<Data>,
        releases: Releases,
    ) -> Result<Option<Packet>, String> {
        match data {
            // `undefined`, which has no property `base64`.
            None => Err("Cannot read properties of undefined (reading 'base64')".to_owned()),
            Some(Data::Text(text)) => {
                if self.partial.is_some() {
                    return Err("got plaintext data when reconstructing a packet".to_owned());
                }
                let (mut packet, attachments) = decode(text.text.units(), releases)?;
                packet.kind = match packet.kind {
                    Kind::BinaryEvent => Kind::Event,
                    Kind::BinaryAck => Kind::Ack,
                    _ => return Ok(Some(packet)),
                };
                self.partial = Some((packet, attachments, Vec::new()));
                Ok(None)
            }
            Some(Data::Binary(bytes)) => {
                let Some((_, wanted, came)) = &mut self.partial else {
                    return Err("got binary data when not reconstructing a packet".to_owned());
                };
                came.push(node::buffer(bytes.into()));
                if came.len() < *wanted {
                    return Ok(None);
                }
                let (mut packet, _, came) = self.partial.take().expect("it is there");
                if let Some(data) = &packet.data {
                    packet.data = Some(stack::room(|| reconstruct(data, &came, releases, 0))?);
                }
                Ok(Some(packet))
            }
        }
    }

    pub(super) fn destroy(&mut self) {
        self.partial = None;
    }
}

/// `_reconstructPacket()`
fn reconstruct(
    value: &Value,
    came: &[Value],
    releases: Releases,
    depth: usize,
) -> Result<Value, String> {
    stack::check().map_err(|_| "Maximum call stack size exceeded".to_owned())?;
    if !value.truthy() {
        return Ok(value.clone());
    }
    if releases.strict_payloads && depth > MAX_DEPTH {
        return Err("Maximum nesting depth exceeded".to_owned());
    }
    match value {
        Value::Array(items) => {
            let count = items.borrow().len();
            for index in 0..count {
                let item = items.borrow()[index].clone();
                let item = reconstruct(&item, came, releases, depth + 1)?;
                items.borrow()[index] = item;
            }
        }
        Value::Object(object) => {
            let read = |key: &str| object.borrow().get(&JsString::from(key)).cloned();
            if matches!(read("_placeholder"), Some(Value::Bool(true))) {
                let index = match read("num") {
                    Some(Value::Number(n)) if n >= 0.0 && n < came.len() as f64 => n,
                    _ => return Err("illegal attachments".to_owned()),
                };
                if index.fract() == 0.0 {
                    return Ok(came[index as usize].clone());
                }
                if releases.strict_payloads {
                    return Err("illegal attachments".to_owned());
                }
                return Ok(Value::Undefined);
            }
            for (key, item) in entries(value) {
                let item = reconstruct(&item, came, releases, depth + 1)?;
                object.borrow().set(key, item);
            }
        }
        _ => {}
    }
    Ok(value.clone())
}

/// `Number(char)` of one character: white space is 0.
fn digit(unit: u16) -> Option<u8> {
    match unit {
        0x30..=0x39 => Some((unit - 0x30) as u8),
        _ if number::is_js_whitespace(unit) => Some(0),
        _ => None,
    }
}

fn to_number(units: &[u16]) -> f64 {
    number::from_js_string(&JsString::from_units(units.to_vec()))
}

/// `decodeString()`: the packet, and how many attachments it announces.
fn decode(text: &[u16], releases: Releases) -> Result<(Packet, usize), String> {
    // `Number('')` is 0 too.
    let kind = match text.first().map_or(Some(0), |&unit| digit(unit)) {
        Some(0) => Kind::Connect,
        Some(1) => Kind::Disconnect,
        Some(2) => Kind::Event,
        Some(3) => Kind::Ack,
        Some(4) => Kind::ConnectError,
        Some(5) => Kind::BinaryEvent,
        Some(6) => Kind::BinaryAck,
        // `Number(text.charAt(0))`
        _ => {
            let kind = to_number(&text[..1]);
            return Err(format!("unknown packet type {}", number::to_string(kind)));
        }
    };
    let find = |from: usize, wanted: u8| {
        let found = text
            .iter()
            .skip(from)
            .position(|&unit| unit == u16::from(wanted));
        found.map_or(text.len(), |at| from + at)
    };
    // The next character to look at.
    let mut at = 1;
    let mut attachments = 0;
    if matches!(kind, Kind::BinaryEvent | Kind::BinaryAck) {
        let end = find(1, b'-');
        let count = to_number(&text[1..end]);
        if end == text.len() || count.is_nan() || count.fract() != 0.0 || count < 1.0 {
            return Err("Illegal attachments".to_owned());
        }
        if count > MAX_ATTACHMENTS {
            return Err("too many attachments".to_owned());
        }
        attachments = count as usize;
        at = end + 1;
    }
    let mut namespace = JsString::from("/");
    if text.get(at) == Some(&u16::from(b'/')) {
        let end = find(at, b',');
        namespace = JsString::from_units(text[at..end].to_vec());
        at = end + 1;
    }
    let mut id = None;
    let rest = text.get(at..).unwrap_or_default();
    let digits = rest.iter().take_while(|&&unit| digit(unit).is_some());
    let digits = digits.count();
    if digits > 0 {
        id = Some(to_number(&rest[..digits]));
    }
    let payload = &rest[digits..];
    let mut data = None;
    if !payload.is_empty() {
        data = json::parse(&JsString::from_units(payload.to_vec())).ok();
        if data.is_none() && !releases.strict_payloads {
            return Err("invalid payload".to_owned());
        }
    }
    if (releases.strict_payloads || data.is_some()) && !is_valid(kind, data.as_ref(), releases) {
        return Err("invalid payload".to_owned());
    }
    let packet = Packet {
        kind,
        namespace,
        id,
        data,
    };
    Ok((packet, attachments))
}

/// `Decoder.isPayloadValid()`
fn is_valid(kind: Kind, payload: Option<&Value>, releases: Releases) -> bool {
    let fits = |length: usize| !releases.strict_payloads || length <= MAX_ELEMENTS;
    match (kind, payload) {
        (Kind::Connect | Kind::Disconnect, None) => true,
        (Kind::Connect, Some(payload)) => matches!(payload, Value::Object(_)),
        (Kind::ConnectError, Some(payload)) => {
            matches!(payload, Value::Object(_) | Value::String(_))
        }
        (Kind::Event | Kind::BinaryEvent, Some(Value::Array(items))) => {
            let items = items.borrow();
            let named = match items.first() {
                Some(Value::Number(_)) => true,
                Some(Value::String(name)) => !is_reserved(name),
                _ => false,
            };
            named && fits(items.len())
        }
        (Kind::Ack | Kind::BinaryAck, Some(Value::Array(items))) => fits(items.borrow().len()),
        _ => false,
    }
}

/// The text of the messages, and the bytes, as the tests write them.
#[doc(hidden)]
pub mod probe {
    use super::*;

    /// `Decoder.add()` of each message in turn: a packet as JSON, `null` while attachments
    /// are missing, or the error, which ends it.
    pub fn decode_all(messages: Vec<Result<JsString, Vec<u8>>>, releases: Releases) -> Vec<String> {
        let mut decoder = Decoder::default();
        let mut out = Vec::new();
        for message in messages {
            let data = match message {
                Ok(text) => Data::Text(Text::new(text)),
                Err(bytes) => Data::Binary(bytes.into()),
            };
            match decoder.add(Some(data), releases) {
                Ok(None) => out.push("null".to_owned()),
                Ok(Some(packet)) => out.push(shown(&packet)),
                Err(message) => {
                    out.push(format!("error {message}"));
                    break;
                }
            }
        }
        out
    }

    fn shown(packet: &Packet) -> String {
        let mut object = Object::new();
        let mut set = |key: &str, value: Value| object.set(JsString::from(key), value);
        set("type", Value::Number(packet.kind as u8 as f64));
        set("nsp", Value::String(packet.namespace.clone()));
        if let Some(id) = packet.id {
            set("id", Value::String(number::to_string(id).into()));
        }
        if let Some(data) = &packet.data {
            set("data", data.clone());
        }
        match json::stringify(&Value::from_object(object)) {
            Ok(Some(json)) => json.to_string_lossy(),
            _ => "unwritable".to_owned(),
        }
    }

    /// `Encoder.encode()` of an event; bytes are shown as hexadecimal digits.
    pub fn encode_event(
        namespace: &str,
        id: Option<f64>,
        data: Value,
    ) -> Result<Vec<String>, Thrown> {
        let packet = Packet {
            kind: Kind::Event,
            namespace: JsString::from(namespace),
            id,
            data: Some(data),
        };
        let shown = |data: Data| match data {
            Data::Text(text) => text.text.to_string_lossy(),
            Data::Binary(bytes) => bytes.iter().map(|byte| format!("{byte:02x}")).collect(),
        };
        Ok(encode(&packet)?.into_iter().map(shown).collect())
    }

    /// `decodePayload()` and `encodePayload()` of engine.io-parser, there and back.
    pub fn payload(text: &JsString) -> (Vec<String>, JsString) {
        let packets = super::super::packet::decode_payload(text);
        let shown = packets.iter().map(|packet| match &packet.data {
            None => format!("{:?}", packet.kind),
            Some(Data::Text(text)) => format!("{:?} {}", packet.kind, text.text.to_string_lossy()),
            Some(Data::Binary(bytes)) => {
                let hex = bytes.iter().map(|byte| format!("{byte:02x}"));
                format!("{:?} bytes {}", packet.kind, hex.collect::<String>())
            }
        });
        let shown = shown.collect();
        let whole = packets
            .into_iter()
            .filter(|packet| packet.kind != super::super::packet::Kind::Error);
        let whole = whole.collect::<Vec<_>>();
        (shown, super::super::packet::encode_payload(&whole))
    }
}
