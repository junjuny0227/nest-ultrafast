//! Frames: ws's `Receiver` (`lib/receiver.js`) without extensions, and what its `Sender`
//! writes (`lib/sender.js`).

use std::{borrow::Cow, collections::VecDeque};

use bytes::{Buf, Bytes};

use crate::exception::Thrown;

/// ws's `maxFragments` and `maxBufferedChunks`: against a client that sends a message in
/// tiny pieces.
const MAX_FRAGMENTS: usize = 16 * 1024;
pub(super) const MAX_BUFFERED_CHUNKS: usize = 256 * 1024;

const TEXT: u8 = 1;
const BINARY: u8 = 2;
const CLOSE: u8 = 8;
const PING: u8 = 9;
const PONG: u8 = 10;

/// A message from the client: ws gives a `Buffer` for text too.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
    pub data: Vec<u8>,
    pub binary: bool,
}

/// What a whole frame, or the last one of a message, says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Event {
    Message(Message),
    Ping(Vec<u8>),
    Pong(Vec<u8>),
    /// 1005 when the frame has no code.
    Close(u16, Vec<u8>),
}

/// The error a client's bytes cause, as ws creates it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProtocolError {
    /// `RangeError` or `Error`.
    pub name: &'static str,
    pub message: Cow<'static, str>,
    /// `error.code`
    pub code: &'static str,
    /// `error[Symbol('status-code')]`: the code of the close frame it is answered with.
    pub status: u16,
}

impl ProtocolError {
    /// The error as the application gets it.
    pub fn thrown(&self) -> Thrown {
        Thrown::exact_error(format!("{}: {}", self.name, self.message))
            .showing("code", format!("'{}'", self.code))
            .showing("Symbol(status-code)", self.status.to_string())
    }

    fn new(message: impl Into<Cow<'static, str>>, code: &'static str, status: u16) -> Self {
        ProtocolError {
            name: "RangeError",
            message: message.into(),
            code,
            status,
        }
    }

    fn utf8() -> Self {
        ProtocolError {
            name: "Error",
            ..ProtocolError::new(
                "Invalid WebSocket frame: invalid UTF-8 sequence",
                "WS_ERR_INVALID_UTF8",
                1007,
            )
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum State {
    Info,
    Length16,
    Length64,
    Mask,
    Data,
}

/// Reads a client's frames from the chunks its socket gives.
pub(super) struct Receiver {
    /// The longest message, 0 for any.
    max_payload: u64,
    max_chunks: usize,
    /// What came and is not consumed, chunk by chunk, since ws limits their number.
    chunks: VecDeque<Bytes>,
    buffered: u64,
    state: State,
    fin: bool,
    opcode: u8,
    length: u64,
    mask: [u8; 4],
    /// The opcode of the message whose fragments come, 0 between messages.
    fragmented: u8,
    fragments: usize,
    /// The sum of the lengths its frames announced, and what came of it.
    announced: u64,
    message: Vec<u8>,
}

impl Receiver {
    pub(super) fn new(max_payload: u64, max_chunks: usize) -> Receiver {
        Receiver {
            max_payload,
            max_chunks,
            chunks: VecDeque::new(),
            buffered: 0,
            state: State::Info,
            fin: false,
            opcode: 0,
            length: 0,
            mask: [0; 4],
            fragmented: 0,
            fragments: 0,
            announced: 0,
            message: Vec::new(),
        }
    }

    /// The events of every frame that is whole with `chunk`. After a close frame or an
    /// error nothing is read any more.
    pub(super) fn write(&mut self, chunk: Bytes) -> (Vec<Event>, Option<ProtocolError>) {
        let mut events = Vec::new();
        if self.chunks.len() >= self.max_chunks {
            let error = ProtocolError::new(
                "Too many buffered chunks",
                "WS_ERR_TOO_MANY_BUFFERED_PARTS",
                1008,
            );
            return (events, Some(error));
        }
        self.buffered += chunk.len() as u64;
        self.chunks.push_back(chunk);
        let error = loop {
            match self.step() {
                Ok(None) => break None,
                Ok(Some(None)) => {}
                Ok(Some(Some(event))) => {
                    let last = matches!(event, Event::Close(..));
                    events.push(event);
                    if last {
                        break None;
                    }
                }
                Err(error) => break Some(error),
            }
        };
        (events, error)
    }

    /// One state of `startLoop()`: `None` when it needs more bytes.
    fn step(&mut self) -> Result<Option<Option<Event>>, ProtocolError> {
        match self.state {
            State::Info => {
                let Some(info) = self.take::<2>() else {
                    return Ok(None);
                };
                self.info(info)?;
            }
            State::Length16 => {
                let Some(length) = self.take::<2>() else {
                    return Ok(None);
                };
                self.length = u16::from_be_bytes(length).into();
                self.have_length()?;
            }
            State::Length64 => {
                let Some(length) = self.take::<8>() else {
                    return Ok(None);
                };
                self.length = u64::from_be_bytes(length);
                if self.length > (1 << 53) - 1 {
                    return Err(ProtocolError::new(
                        "Unsupported WebSocket frame: payload length > 2^53 - 1",
                        "WS_ERR_UNSUPPORTED_DATA_PAYLOAD_LENGTH",
                        1009,
                    ));
                }
                self.have_length()?;
            }
            State::Mask => {
                let Some(mask) = self.take::<4>() else {
                    return Ok(None);
                };
                self.mask = mask;
                self.state = State::Data;
            }
            State::Data => {
                if self.buffered < self.length {
                    return Ok(None);
                }
                return self.data().map(Some);
            }
        }
        Ok(Some(None))
    }

    fn take<const N: usize>(&mut self) -> Option<[u8; N]> {
        if self.buffered < N as u64 {
            return None;
        }
        let mut taken = [0; N];
        let mut at = 0;
        self.consume(N as u64, |part| {
            taken[at..at + part.len()].copy_from_slice(part);
            at += part.len();
        });
        Some(taken)
    }

    /// Gives `n` bytes that are there to `each`, in their parts.
    fn consume(&mut self, n: u64, mut each: impl FnMut(&[u8])) {
        self.buffered -= n;
        let mut left = n as usize;
        while left > 0 {
            let chunk = self.chunks.front_mut().expect("`n` bytes are buffered");
            let part = left.min(chunk.len());
            each(&chunk[..part]);
            left -= part;
            if part == chunk.len() {
                self.chunks.pop_front();
            } else {
                chunk.advance(part);
            }
        }
    }

    /// The first two bytes of a frame.
    fn info(&mut self, [first, second]: [u8; 2]) -> Result<(), ProtocolError> {
        let wrong = |what: &str, code| {
            let message = format!("Invalid WebSocket frame: {what}");
            Err(ProtocolError::new(message, code, 1002))
        };
        if first & 0x30 != 0 {
            return wrong("RSV2 and RSV3 must be clear", "WS_ERR_UNEXPECTED_RSV_2_3");
        }
        // It would mark a compressed message; no extension is ever negotiated.
        if first & 0x40 != 0 {
            return wrong("RSV1 must be clear", "WS_ERR_UNEXPECTED_RSV_1");
        }
        self.fin = first & 0x80 != 0;
        self.opcode = first & 0x0F;
        self.length = (second & 0x7F).into();
        match self.opcode {
            0 if self.fragmented != 0 => self.opcode = self.fragmented,
            TEXT | BINARY if self.fragmented == 0 => {}
            CLOSE | PING | PONG => {
                if !self.fin {
                    return wrong("FIN must be set", "WS_ERR_EXPECTED_FIN");
                }
                if self.length > 125 || self.opcode == CLOSE && self.length == 1 {
                    return wrong(
                        &format!("invalid payload length {}", self.length),
                        "WS_ERR_INVALID_CONTROL_PAYLOAD_LENGTH",
                    );
                }
            }
            _ => {
                return wrong(
                    &format!("invalid opcode {}", self.opcode),
                    "WS_ERR_INVALID_OPCODE",
                );
            }
        }
        if !self.fin && self.fragmented == 0 {
            self.fragmented = self.opcode;
        }
        if second & 0x80 == 0 {
            return wrong("MASK must be set", "WS_ERR_EXPECTED_MASK");
        }
        match self.length {
            126 => self.state = State::Length16,
            127 => self.state = State::Length64,
            _ => return self.have_length(),
        }
        Ok(())
    }

    fn have_length(&mut self) -> Result<(), ProtocolError> {
        if self.opcode < CLOSE {
            self.announced += self.length;
            if self.length > 0 && self.max_payload > 0 && self.announced > self.max_payload {
                return Err(ProtocolError::new(
                    "Max payload size exceeded",
                    "WS_ERR_UNSUPPORTED_MESSAGE_LENGTH",
                    1009,
                ));
            }
        }
        self.state = State::Mask;
        Ok(())
    }

    /// The payload, all of which is there.
    fn data(&mut self) -> Result<Option<Event>, ProtocolError> {
        let control = self.opcode >= CLOSE;
        let mut into = if control {
            Vec::new()
        } else {
            std::mem::take(&mut self.message)
        };
        let from = into.len();
        into.reserve(self.length as usize);
        self.consume(self.length, |part| into.extend_from_slice(part));
        unmask(&mut into[from..], self.mask);
        self.state = State::Info;
        if control {
            return self.control(into).map(Some);
        }
        self.fragments += 1;
        if self.fragments > MAX_FRAGMENTS {
            return Err(ProtocolError::new(
                "Too many message fragments",
                "WS_ERR_TOO_MANY_BUFFERED_PARTS",
                1008,
            ));
        }
        if !self.fin {
            self.message = into;
            return Ok(None);
        }
        self.announced = 0;
        self.fragmented = 0;
        self.fragments = 0;
        let binary = self.opcode == BINARY;
        if !binary && std::str::from_utf8(&into).is_err() {
            return Err(ProtocolError::utf8());
        }
        Ok(Some(Event::Message(Message { data: into, binary })))
    }

    fn control(&self, data: Vec<u8>) -> Result<Event, ProtocolError> {
        match self.opcode {
            PING => return Ok(Event::Ping(data)),
            PONG => return Ok(Event::Pong(data)),
            _ => {}
        }
        let Some((code, reason)) = data.split_first_chunk::<2>() else {
            return Ok(Event::Close(1005, data));
        };
        let code = u16::from_be_bytes(*code);
        if !is_valid_status_code(code) {
            let message = format!("Invalid WebSocket frame: invalid status code {code}");
            return Err(ProtocolError::new(
                message,
                "WS_ERR_INVALID_CLOSE_CODE",
                1002,
            ));
        }
        if std::str::from_utf8(reason).is_err() {
            return Err(ProtocolError::utf8());
        }
        Ok(Event::Close(code, reason.to_vec()))
    }
}

/// Whether a close frame may have the code.
pub(super) fn is_valid_status_code(code: u16) -> bool {
    matches!(code, 1000..=1003 | 1007..=1014 | 3000..=4999)
}

fn unmask(data: &mut [u8], mask: [u8; 4]) {
    if mask == [0; 4] {
        return;
    }
    let wide = u64::from_ne_bytes([
        mask[0], mask[1], mask[2], mask[3], mask[0], mask[1], mask[2], mask[3],
    ]);
    let (words, rest) = data.as_chunks_mut::<8>();
    for word in words {
        *word = (u64::from_ne_bytes(*word) ^ wide).to_ne_bytes();
    }
    for (byte, mask) in rest.iter_mut().zip(mask.iter().cycle()) {
        *byte ^= mask;
    }
}

/// A whole frame of the server's, which are never masked.
fn frame(opcode: u8, payload: &[u8]) -> Vec<u8> {
    let mut frame = Vec::with_capacity(payload.len() + 10);
    frame.push(0x80 | opcode);
    match payload.len() {
        length @ 0..=125 => frame.push(length as u8),
        length @ 126..=0xFFFF => {
            frame.push(126);
            frame.extend_from_slice(&(length as u16).to_be_bytes());
        }
        length => {
            frame.push(127);
            frame.extend_from_slice(&(length as u64).to_be_bytes());
        }
    }
    frame.extend_from_slice(payload);
    frame
}

#[cfg(feature = "socketio")]
pub(crate) fn message(data: &[u8], binary: bool) -> Vec<u8> {
    frame(if binary { BINARY } else { TEXT }, data)
}

/// A frame of a message that `client.send(data, { fin })` sends in pieces: `opcode` is 0 for
/// all but the first.
pub(super) fn piece(data: &[u8], binary: bool, first: bool, fin: bool) -> Vec<u8> {
    let opcode = match (first, binary) {
        (false, _) => 0,
        (true, true) => BINARY,
        (true, false) => TEXT,
    };
    let mut frame = frame(opcode, data);
    if !fin {
        frame[0] &= 0x7f;
    }
    frame
}

pub(super) fn ping(data: &[u8]) -> Vec<u8> {
    frame(PING, data)
}

pub(super) fn pong(data: &[u8]) -> Vec<u8> {
    frame(PONG, data)
}

/// Without a code the frame is empty.
pub(super) fn close(code: Option<u16>, reason: &[u8]) -> Vec<u8> {
    let mut payload = Vec::with_capacity(2 + reason.len());
    if let Some(code) = code {
        payload.extend_from_slice(&code.to_be_bytes());
        payload.extend_from_slice(reason);
    }
    frame(CLOSE, &payload)
}
