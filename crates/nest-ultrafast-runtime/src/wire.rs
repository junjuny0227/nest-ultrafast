//! What Node's HTTP parser (llhttp) decides about a connection's bytes, in front of hyper.
//!
//! Node answers a request that breaks the protocol, or a body that ends early, itself: a
//! raw `400 Bad Request`, then the connection is closed, also after the request got its
//! answer. hyper reads leniently, and tells the service nothing about such a body but an
//! error. So the connection's stream follows the framing of what it hands to hyper
//! ([`Gate`]); at the first byte Node refuses, hyper sees the end of the stream, and
//! [`Connection::finish`] sends Node's answer once hyper is done.
//!
//! The stream also writes [`LENGTH_MARKER`] as `Content-Length`.

use std::{
    io,
    pin::Pin,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU16, AtomicU64, Ordering},
    },
    task::{Context, Poll, ready},
    time::{Duration, Instant},
};

use tokio::{
    io::{AsyncRead, AsyncWrite, AsyncWriteExt, ReadBuf},
    net::TcpStream,
};

/// Node's `maxHeaderSize` (16 KiB): what it counts is the target, the names and values.
const MAX_HEADER_SIZE: usize = 16 * 1024;

/// Node's `server.requestTimeout`: how long a request may take to arrive.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(300);
/// Node's `connectionsCheckingInterval`.
pub(crate) const CHECK_INTERVAL: Duration = Duration::from_secs(30);

/// What the connection's stream and the requests on it tell each other.
pub(crate) struct Talk {
    /// The status of Node's answer to bytes its parser refuses, once hyper came to them;
    /// 0 before.
    refused: AtomicU16,
    /// The refused bytes came with the head of the request being answered, before any of
    /// its body.
    early: AtomicBool,
    /// A request waits for its answer.
    waiting: AtomicBool,
    /// Nothing may follow the answer that was sent: its body still streams, or Node
    /// destroys the socket without a word.
    silent: AtomicBool,
    /// When the body still arriving began to, in milliseconds since `started`, plus one; 0
    /// without one.
    receiving: AtomicU64,
    started: Instant,
    /// A response with [`LENGTH_MARKER`] is on its way.
    pub(crate) marked: AtomicBool,
}

impl Talk {
    pub(crate) fn new() -> Talk {
        Talk {
            refused: AtomicU16::new(0),
            early: AtomicBool::new(false),
            waiting: AtomicBool::new(false),
            silent: AtomicBool::new(false),
            receiving: AtomicU64::new(0),
            started: Instant::now(),
            marked: AtomicBool::new(false),
        }
    }

    /// A request's body begins to arrive, or nobody waits for more of it.
    pub(crate) fn receiving(&self, on: bool) {
        let now = if on { self.now() } else { 0 };
        self.receiving.store(now, Ordering::Relaxed);
    }

    fn now(&self) -> u64 {
        self.started.elapsed().as_millis() as u64 + 1
    }

    /// Whether the request's body took longer than Node's `server.requestTimeout`: Node
    /// answers 408 then. Asked every [`CHECK_INTERVAL`], as Node does.
    pub(crate) fn timed_out(&self) -> bool {
        let since = self.receiving.load(Ordering::Relaxed);
        let late = since != 0 && self.now() - since > REQUEST_TIMEOUT.as_millis() as u64;
        if late {
            self.refuse(408);
        }
        late
    }

    /// A request arrived, whose answer [`Talk::answered`] ends.
    pub(crate) fn asked(&self) {
        self.waiting.store(true, Ordering::Relaxed);
    }

    pub(crate) fn answered(&self) {
        self.waiting.store(false, Ordering::Relaxed);
    }

    pub(crate) fn silence(&self, silent: bool) {
        self.silent.store(silent, Ordering::Relaxed);
    }

    /// Whether what follows the head of the request being answered is refused already.
    pub(crate) fn refused_early(&self) -> bool {
        self.early.load(Ordering::Relaxed)
    }

    /// Ends the connection with `status`, as [`Gate`] does for bytes Node refuses.
    pub(crate) fn refuse(&self, status: u16) {
        self.refused.store(status, Ordering::Relaxed);
    }

    /// Whether Node gives up on a request that has no answer yet.
    pub(crate) fn gave_up(&self) -> bool {
        self.refused.load(Ordering::Relaxed) != 0 && self.waiting.load(Ordering::Relaxed)
    }

    /// The status of the answer to send before the connection is closed, if any.
    fn last_word(&self) -> Option<u16> {
        let status = self.refused.load(Ordering::Relaxed);
        (status != 0 && !self.silent.load(Ordering::Relaxed)).then_some(status)
    }
}

/// Where the next byte belongs.
#[derive(Clone, Copy, Debug, PartialEq)]
enum At {
    /// A request's head, line by line.
    Head,
    /// So many bytes of a body with a `Content-Length`.
    Length(u64),
    /// A chunk's size line.
    Size,
    /// So many bytes of a chunk.
    Chunk(u64),
    /// The line end after a chunk.
    ChunkEnd,
    /// The trailer, line by line.
    Trailer,
}

/// The head read so far.
#[derive(Default)]
struct Head {
    request_line: bool,
    counted: usize,
    length: Option<u64>,
    chunked: bool,
}

/// The framing of a connection's requests, as strict as Node reads them.
struct Gate {
    at: At,
    head: Head,
    /// The start of a line whose end has not arrived.
    line: Vec<u8>,
    /// Some of the current request's body was handed on.
    body: bool,
}

impl Gate {
    fn new() -> Gate {
        Gate {
            at: At::Head,
            head: Head::default(),
            line: Vec::new(),
            body: false,
        }
    }

    /// Whether the connection may end here.
    fn idle(&self) -> bool {
        self.at == At::Head && !self.head.request_line && self.line.is_empty()
    }

    /// Follows `bytes`: the first position Node refuses and the status it answers.
    fn follow(&mut self, bytes: &[u8]) -> Result<(), (usize, u16)> {
        let mut at = 0;
        while at < bytes.len() {
            let rest = &bytes[at..];
            match &mut self.at {
                At::Length(left) | At::Chunk(left) => {
                    let taken = (*left).min(rest.len() as u64);
                    *left -= taken;
                    self.body = true;
                    if *left == 0 {
                        self.at = match self.at {
                            At::Length(_) => At::Head,
                            _ => At::ChunkEnd,
                        };
                    }
                    at += taken as usize;
                }
                At::Head | At::Size | At::ChunkEnd | At::Trailer => {
                    let end = rest.iter().position(|&byte| byte == b'\n');
                    let taken = end.map_or(rest.len(), |end| end + 1);
                    // A line longer than any head: no need to wait for its end.
                    if self.line.len() + taken > MAX_HEADER_SIZE + 1024 {
                        return Err((at, if self.at == At::Size { 413 } else { 431 }));
                    }
                    if end.is_none() {
                        self.line.extend_from_slice(rest);
                        self.early_line().map_err(|status| (at, status))?;
                        return Ok(());
                    }
                    let result = if self.line.is_empty() {
                        self.line(&rest[..taken])
                    } else {
                        let mut line = std::mem::take(&mut self.line);
                        line.extend_from_slice(&rest[..taken]);
                        self.line(&line)
                    };
                    result.map_err(|status| (at, status))?;
                    at += taken;
                }
            }
        }
        Ok(())
    }

    /// The start of a line that no end can mend: a chunk size that is no number.
    fn early_line(&self) -> Result<(), u16> {
        let wrong = match self.at {
            At::Size => self.line.first().is_some_and(|b| !b.is_ascii_hexdigit()),
            At::ChunkEnd => self.line != b"\r",
            _ => false,
        };
        if wrong { Err(400) } else { Ok(()) }
    }

    /// One whole line, with its line end.
    fn line(&mut self, line: &[u8]) -> Result<(), u16> {
        let line = line.strip_suffix(b"\r\n").ok_or(400u16)?;
        match self.at {
            At::Head => return self.head_line(line),
            At::Size => {
                let digits = line
                    .iter()
                    .position(|b| !b.is_ascii_hexdigit())
                    .unwrap_or(line.len());
                if digits == 0 || !matches!(line.get(digits), None | Some(b';')) {
                    return Err(400);
                }
                let size = line[..digits].iter().try_fold(0u64, |size, &digit| {
                    let digit = (digit as char).to_digit(16)?;
                    size.checked_mul(16)?.checked_add(u64::from(digit))
                });
                self.at = match size {
                    None => return Err(400),
                    Some(0) => At::Trailer,
                    Some(size) => At::Chunk(size),
                };
            }
            At::ChunkEnd if line.is_empty() => self.at = At::Size,
            At::ChunkEnd => return Err(400),
            At::Trailer if line.is_empty() => {
                self.at = At::Head;
                self.head = Head::default();
            }
            At::Trailer => self.count(line.len())?,
            At::Length(_) | At::Chunk(_) => unreachable!("a body's bytes are no lines"),
        }
        Ok(())
    }

    fn count(&mut self, bytes: usize) -> Result<(), u16> {
        self.head.counted += bytes;
        if self.head.counted >= MAX_HEADER_SIZE {
            return Err(431);
        }
        Ok(())
    }

    fn head_line(&mut self, line: &[u8]) -> Result<(), u16> {
        if !self.head.request_line {
            // Empty lines may come before a request.
            if !line.is_empty() {
                self.head.request_line = true;
                self.body = false;
            }
            return Ok(());
        }
        if line.is_empty() {
            let head = std::mem::take(&mut self.head);
            self.at = match head.length {
                _ if head.chunked => At::Size,
                Some(length) if length > 0 => At::Length(length),
                _ => At::Head,
            };
            return Ok(());
        }
        let Some(colon) = line.iter().position(|&byte| byte == b':') else {
            return Ok(());
        };
        let (name, value) = (&line[..colon], line[colon + 1..].trim_ascii());
        if name.eq_ignore_ascii_case(b"content-length") {
            // What hyper takes for a length; it refuses the rest.
            self.head.length = std::str::from_utf8(value)
                .ok()
                .and_then(|value| value.parse().ok());
        } else if name.eq_ignore_ascii_case(b"transfer-encoding") {
            self.head.chunked = true;
        }
        Ok(())
    }
}

/// A connection's stream between the socket and hyper.
pub(crate) struct Connection {
    socket: TcpStream,
    gate: Gate,
    /// What the gate refused, until hyper has read all that came before.
    refused: Option<u16>,
    talk: Arc<Talk>,
    written: &'static Written,
    /// How much of the renamed header a partial write already sent.
    sent: usize,
}

impl Connection {
    pub(crate) fn new(socket: TcpStream, talk: Arc<Talk>, title_case: bool) -> Connection {
        Connection {
            socket,
            gate: Gate::new(),
            refused: None,
            talk,
            written: if title_case { &TITLE_CASE } else { &LOWER_CASE },
            sent: 0,
        }
    }

    /// Closes the connection once hyper is done with it, after Node's answer to bytes it
    /// refuses.
    pub(crate) async fn finish(mut self, answer: impl FnOnce(u16) -> Vec<u8>) {
        if let Some(status) = self.talk.last_word() {
            // Not waited for: a client that does not read gets no answer.
            let _ = self.socket.try_write(&answer(status));
        }
        let _ = self.socket.shutdown().await;
    }
}

impl AsyncRead for Connection {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let this = &mut *self;
        if let Some(status) = this.refused {
            this.talk.refuse(status);
            return Poll::Ready(Ok(()));
        }
        let before = buf.filled().len();
        ready!(Pin::new(&mut this.socket).poll_read(cx, buf))?;
        let read = &buf.filled()[before..];
        if read.is_empty() {
            // `parser.finish()`: the end of the stream inside a request.
            if !this.gate.idle() {
                this.talk.refuse(400);
            }
            return Poll::Ready(Ok(()));
        }
        if let Err((at, status)) = this.gate.follow(read) {
            this.refused = Some(status);
            this.talk.early.store(!this.gate.body, Ordering::Relaxed);
            buf.set_filled(before + at);
            if at == 0 {
                this.talk.refuse(status);
            }
        }
        Poll::Ready(Ok(()))
    }
}

/// The header that stands for `Content-Length` on a 204 or 304 response, as long as
/// `Content-Length`, so renaming it changes no length; and both names as hyper writes
/// them, in title case (Express) or lower case (Fastify).
pub(crate) const LENGTH_MARKER: &str = "x-nu-zero-len0";
const TITLE_CASE: Written = Written {
    marker: b"X-Nu-Zero-Len0: ",
    length: b"Content-Length: ",
};
const LOWER_CASE: Written = Written {
    marker: b"x-nu-zero-len0: ",
    length: b"content-length: ",
};

struct Written {
    marker: &'static [u8],
    length: &'static [u8],
}

/// Writes [`LENGTH_MARKER`] as `Content-Length`. It only looks at what it writes while a
/// response with the marker is on its way.
impl AsyncWrite for Connection {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        let this = &mut *self;
        if !this.talk.marked.load(Ordering::Relaxed) {
            return Pin::new(&mut this.socket).poll_write(cx, buf);
        }
        // The rest of a renamed header a partial write cut.
        if this.sent > 0 {
            let rest = &this.written.length[this.sent..];
            let n = ready!(Pin::new(&mut this.socket).poll_write(cx, rest))?;
            this.renamed(n);
            return Poll::Ready(Ok(n));
        }
        match buf
            .windows(this.written.marker.len())
            .position(|window| window == this.written.marker)
        {
            // Up to the marker first, so that it starts a write of its own.
            Some(at) if at > 0 => Pin::new(&mut this.socket).poll_write(cx, &buf[..at]),
            Some(_) => {
                let n = ready!(Pin::new(&mut this.socket).poll_write(cx, this.written.length))?;
                this.renamed(n);
                Poll::Ready(Ok(n))
            }
            None => Pin::new(&mut this.socket).poll_write(cx, buf),
        }
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.socket).poll_flush(cx)
    }

    /// [`Connection::finish`] closes the socket.
    fn poll_shutdown(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Ready(Ok(()))
    }
}

impl Connection {
    /// `n` more bytes of the renamed header are written; once all are, the writer stops
    /// looking.
    fn renamed(&mut self, n: usize) {
        self.sent += n;
        if self.sent >= self.written.length.len() {
            self.sent = 0;
            self.talk.marked.store(false, Ordering::Relaxed);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Gate;

    /// Where the gate refuses `text` when it arrives in pieces of `size` bytes.
    fn refused(text: &str, size: usize) -> Option<u16> {
        let mut gate = Gate::new();
        for piece in text.as_bytes().chunks(size) {
            if let Err((_, status)) = gate.follow(piece) {
                return Some(status);
            }
        }
        (!gate.idle()).then_some(0)
    }

    /// A connection's bytes are read alike however they are cut (0: more has to come).
    #[test]
    fn framing_does_not_depend_on_how_the_bytes_arrive() {
        let chunked = "POST / HTTP/1.1\r\nHost: a\r\nTransfer-Encoding: chunked\r\n\r\n";
        let length = "POST / HTTP/1.1\r\nHost: a\r\nContent-Length: 5\r\n\r\n";
        let rows = [
            (format!("{length}hell"), Some(0)),
            (format!("{length}he\r\nl{length}hello"), None),
            (
                format!(
                    "{chunked}2\r\nhe\r\nA;x=y\r\n0123456789\r\n0\r\nT: 1\r\n\r\n{length}hello"
                ),
                None,
            ),
            (format!("{chunked}2\r\nhello\r\n"), Some(400)),
            (format!("{chunked}zz\r\n"), Some(400)),
            (format!("{chunked}2\nhe\r\n"), Some(400)),
            (format!("{chunked}11111111111111111\r\n"), Some(400)),
            (format!("{chunked}2\r\nhe\r\n"), Some(0)),
        ];
        for (text, expected) in rows {
            for size in 1..=text.len() {
                assert_eq!(refused(&text, size), expected, "{text:?} by {size}");
            }
        }
    }
}
