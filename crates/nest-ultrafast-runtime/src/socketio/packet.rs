//! engine.io-parser 5 (protocol 4): the packets of both transports.

use std::sync::{Arc, OnceLock};

use base64::{
    Engine, alphabet,
    engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig, general_purpose::STANDARD},
};
use bytes::Bytes;

use crate::{js::JsString, ws};

/// Between the packets of one polling body.
const SEPARATOR: u16 = 0x1e;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Open = 0,
    Close = 1,
    Ping = 2,
    Pong = 3,
    Message = 4,
    Upgrade = 5,
    Noop = 6,
    /// No packet: the other side does not speak the protocol.
    Error,
}

/// A text, which many clients may be sent: its frame is made once.
#[derive(Debug)]
pub(super) struct Text {
    pub(super) text: JsString,
    frame: OnceLock<Vec<u8>>,
}

impl Text {
    pub(super) fn new(text: JsString) -> Arc<Text> {
        Arc::new(Text {
            text,
            frame: OnceLock::new(),
        })
    }
}

#[derive(Clone, Debug)]
pub(super) enum Data {
    Text(Arc<Text>),
    Binary(Bytes),
}

#[derive(Clone, Debug)]
pub(super) struct Packet {
    pub(super) kind: Kind,
    pub(super) data: Option<Data>,
    /// Whether a polling body with it may be compressed.
    pub(super) compress: bool,
}

impl Packet {
    pub(super) fn new(kind: Kind) -> Packet {
        Packet {
            kind,
            data: None,
            compress: false,
        }
    }

    pub(super) fn text(kind: Kind, text: &str) -> Packet {
        Packet {
            data: Some(Data::Text(Text::new(JsString::from(text)))),
            ..Packet::new(kind)
        }
    }

    pub(super) fn is_text(&self, expected: &str) -> bool {
        matches!(&self.data, Some(Data::Text(text)) if text.text.eq_str(expected))
    }
}

/// `encodePacket()` without support for binary: what a polling body has.
fn encode(packet: &Packet, into: &mut JsString) {
    match &packet.data {
        Some(Data::Binary(data)) => {
            into.push_str("b");
            into.push_str(&STANDARD.encode(data));
        }
        data => {
            into.push_unit(u16::from(b'0') + packet.kind as u16);
            if let Some(Data::Text(text)) = data {
                into.push_js(&text.text);
            }
        }
    }
}

/// `encodePayload()`
pub(super) fn encode_payload(packets: &[Packet]) -> JsString {
    let mut payload = JsString::new();
    for (index, packet) in packets.iter().enumerate() {
        if index > 0 {
            payload.push_unit(SEPARATOR);
        }
        encode(packet, &mut payload);
    }
    payload
}

/// The WebSocket frame of a packet; without `binary` (`b64` in the client's query) bytes
/// go as text.
pub(super) fn frame(packet: &Packet, binary: bool) -> Vec<u8> {
    let text = || {
        let mut text = JsString::new();
        encode(packet, &mut text);
        ws::frame(&text.to_utf8(), false)
    };
    match &packet.data {
        Some(Data::Binary(data)) if binary => ws::frame(data, true),
        Some(Data::Text(shared)) if packet.kind == Kind::Message => {
            shared.frame.get_or_init(text).clone()
        }
        _ => text(),
    }
}

/// `decodePacket()` of a text.
pub(super) fn decode(text: &[u16]) -> Packet {
    let Some((&first, rest)) = text.split_first() else {
        return Packet::new(Kind::Error);
    };
    let kind = match first {
        0x62 => {
            return Packet {
                data: Some(Data::Binary(from_base64(rest).into())),
                ..Packet::new(Kind::Message)
            };
        }
        0x30 => Kind::Open,
        0x31 => Kind::Close,
        0x32 => Kind::Ping,
        0x33 => Kind::Pong,
        0x34 => Kind::Message,
        0x35 => Kind::Upgrade,
        0x36 => Kind::Noop,
        _ => return Packet::new(Kind::Error),
    };
    let data = (!rest.is_empty()).then(|| Data::Text(Text::new(JsString::from_units(rest.into()))));
    Packet {
        data,
        ..Packet::new(kind)
    }
}

/// `Buffer.from(text, 'base64')`: both alphabets, what belongs to none is skipped, and `=`
/// ends it.
fn from_base64(text: &[u16]) -> Vec<u8> {
    let digits = text.iter().take_while(|&&unit| unit != u16::from(b'='));
    let mut digits = digits
        .filter_map(|&unit| match u8::try_from(unit).ok()? {
            b'-' => Some(b'+'),
            b'_' => Some(b'/'),
            byte if byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'/') => Some(byte),
            _ => None,
        })
        .collect::<Vec<_>>();
    if digits.len() % 4 == 1 {
        digits.pop();
    }
    const LENIENT: GeneralPurpose = GeneralPurpose::new(
        &alphabet::STANDARD,
        GeneralPurposeConfig::new()
            .with_decode_allow_trailing_bits(true)
            .with_decode_padding_mode(DecodePaddingMode::Indifferent),
    );
    LENIENT.decode(digits).expect("only digits are left")
}

/// `decodePayload()`: it ends with the first packet that is none.
pub(super) fn decode_payload(payload: &JsString) -> Vec<Packet> {
    let mut packets = Vec::new();
    for text in payload.units().split(|&unit| unit == SEPARATOR) {
        let packet = decode(text);
        let wrong = packet.kind == Kind::Error;
        packets.push(packet);
        if wrong {
            break;
        }
    }
    packets
}
