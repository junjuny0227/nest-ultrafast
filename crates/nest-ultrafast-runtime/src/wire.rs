//! What Node's HTTP parser (llhttp) decides about a connection's bytes, in front of hyper.
//!
//! Node answers a request that breaks the protocol, or a body that ends early, itself: a
//! raw `400 Bad Request`, then the connection is closed, also after the request got its
//! answer. hyper reads leniently, and tells the service nothing about such a body but an
//! error. So the connection's stream follows the framing of what it hands to hyper
//! ([`Gate`]); at the first byte Node refuses, hyper sees the end of the stream, and
//! [`Connection::finish`] sends Node's answer once hyper is done.
//!
//! What hyper writes otherwise than Node, the stream changes on its way out ([`Change`]).

use std::{
    io,
    pin::Pin,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU8, AtomicU16, AtomicU64, Ordering},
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
/// The most header lines Node takes in a head, and in a trailer.
pub(crate) const MAX_HEADERS: usize = 1000;
/// The most hyper takes without a buffer of its own for them, which every request would
/// pay for: a connection gets one with the first head that has more ([`Connection::widen`]).
const FEW_HEADERS: usize = 100;
/// Not a status: the head that comes has more than [`FEW_HEADERS`].
const TOO_NARROW: u16 = 2;
/// What Node answers to a `CONNECT` nobody listens for: nothing, it closes the connection.
const WITHOUT_A_WORD: u16 = 1;

/// `http.METHODS`: the methods Node's parser takes.
const METHODS: [&[u8]; 35] = [
    b"ACL",
    b"BIND",
    b"CHECKOUT",
    b"CONNECT",
    b"COPY",
    b"DELETE",
    b"GET",
    b"HEAD",
    b"LINK",
    b"LOCK",
    b"M-SEARCH",
    b"MERGE",
    b"MKACTIVITY",
    b"MKCALENDAR",
    b"MKCOL",
    b"MOVE",
    b"NOTIFY",
    b"OPTIONS",
    b"PATCH",
    b"POST",
    b"PROPFIND",
    b"PROPPATCH",
    b"PURGE",
    b"PUT",
    b"QUERY",
    b"REBIND",
    b"REPORT",
    b"SEARCH",
    b"SOURCE",
    b"SUBSCRIBE",
    b"TRACE",
    b"UNBIND",
    b"UNLINK",
    b"UNLOCK",
    b"UNSUBSCRIBE",
];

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
    /// How many requests the service got.
    requests: AtomicU64,
    /// One waits for its answer.
    waiting: AtomicBool,
    /// Nothing may follow the answer that was sent: its body still streams, or Node
    /// destroys the socket without a word.
    silent: AtomicBool,
    /// A request's body is still arriving.
    receiving: AtomicBool,
    /// What the stream changes in what hyper writes ([`Change`]).
    changes: AtomicU8,
}

/// Something hyper writes otherwise than Node, in the response on its way.
#[derive(Clone, Copy)]
pub(crate) enum Change {
    /// [`LENGTH_MARKER`] is `Content-Length`.
    Length = 1,
    /// The status line says `HTTP/1.1` to a client of HTTP/1.0 too.
    Version = 2,
    /// `100 Continue` comes first, for a request without a body, where hyper has none.
    Continue = 4,
}

impl Talk {
    pub(crate) fn new() -> Talk {
        Talk {
            refused: AtomicU16::new(0),
            early: AtomicBool::new(false),
            requests: AtomicU64::new(0),
            waiting: AtomicBool::new(false),
            silent: AtomicBool::new(false),
            receiving: AtomicBool::new(false),
            changes: AtomicU8::new(0),
        }
    }

    /// A request's body begins to arrive, or nobody waits for more of it.
    pub(crate) fn receiving(&self, on: bool) {
        self.receiving.store(on, Ordering::Relaxed);
    }

    /// Whether the request's body takes longer than Node's `server.requestTimeout`: Node
    /// answers 408 then. Asked every [`CHECK_INTERVAL`], as Node does; `slow` is the request
    /// whose body was still arriving at the last check, and since when, so that requests
    /// need no clock.
    pub(crate) fn timed_out(&self, slow: &mut Option<(u64, Instant)>) -> bool {
        if !self.receiving.load(Ordering::Relaxed) {
            *slow = None;
            return false;
        }
        let request = self.requests.load(Ordering::Relaxed);
        let since = match *slow {
            Some((seen, since)) if seen == request => since,
            _ => slow.insert((request, Instant::now())).1,
        };
        // Checks come a few milliseconds early or late.
        let late = since.elapsed() + Duration::from_secs(1) >= REQUEST_TIMEOUT;
        if late {
            self.refuse(408);
        }
        late
    }

    /// A request arrived, whose answer [`Talk::answered`] ends.
    pub(crate) fn asked(&self) {
        self.requests.fetch_add(1, Ordering::Relaxed);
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

    pub(crate) fn change(&self, change: Change) {
        self.changes.fetch_or(change as u8, Ordering::Relaxed);
    }

    fn changes(&self, change: Change) -> bool {
        self.changes.load(Ordering::Relaxed) & change as u8 != 0
    }

    fn changed(&self, change: Change) {
        self.changes.fetch_and(!(change as u8), Ordering::Relaxed);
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
        (status > WITHOUT_A_WORD && !self.silent.load(Ordering::Relaxed)).then_some(status)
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
    connect: bool,
    /// The bytes and the header lines counted against the limits.
    counted: usize,
    lines: usize,
    length: Option<u64>,
    /// `Transfer-Encoding` is there, and `chunked` its last word.
    encoded: bool,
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
    /// How many requests were.
    requests: u64,
    /// hyper takes [`MAX_HEADERS`] on this connection.
    wide: bool,
}

impl Gate {
    fn new() -> Gate {
        Gate {
            at: At::Head,
            head: Head::default(),
            line: Vec::new(),
            body: false,
            requests: 0,
            wide: false,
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

    /// The start of a line that no end can mend: a chunk size that is no number, a method
    /// that is none.
    fn early_line(&self) -> Result<(), u16> {
        let line = self.line.as_slice();
        let wrong = match self.at {
            At::Size => !line[0].is_ascii_hexdigit(),
            At::ChunkEnd => line != b"\r",
            At::Head if !self.head.request_line && line != b"\r" => {
                match line.iter().position(|&byte| byte == b' ') {
                    Some(end) => !METHODS.contains(&&line[..end]),
                    None => !METHODS.iter().any(|method| method.starts_with(line)),
                }
            }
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
                if digits == 0 || !extensions(&line[digits..]) {
                    return Err(400);
                }
                if line.len() - digits > MAX_HEADER_SIZE + 1 {
                    return Err(413);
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
            At::Trailer => self.header(line)?,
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
                let (method, target) = request_line(line).ok_or(400u16)?;
                self.head.connect = method == b"CONNECT";
                self.count(target.len())?;
            }
            return Ok(());
        }
        if !line.is_empty() {
            return self.header(line);
        }
        let head = std::mem::take(&mut self.head);
        self.at = match head.length {
            _ if head.connect => return Err(WITHOUT_A_WORD),
            Some(_) if head.encoded => return Err(400),
            _ if head.chunked => At::Size,
            _ if head.encoded => return Err(400),
            Some(length) if length > 0 => At::Length(length),
            _ => At::Head,
        };
        self.requests += 1;
        Ok(())
    }

    /// A header line of a head or a trailer.
    fn header(&mut self, line: &[u8]) -> Result<(), u16> {
        let colon = line.iter().position(|&byte| !is_token(byte));
        let Some(colon) = colon.filter(|&at| at > 0 && line[at] == b':') else {
            return Err(400);
        };
        let (name, value) = (&line[..colon], line[colon + 1..].trim_ascii_start());
        if value
            .iter()
            .any(|&byte| (byte < b' ' && byte != b'\t') || byte == 0x7F)
        {
            return Err(400);
        }
        self.head.lines += 1;
        if self.head.lines > MAX_HEADERS {
            return Err(431);
        }
        if self.head.lines > FEW_HEADERS && !self.wide && self.at == At::Head {
            self.head.lines -= 1;
            return Err(TOO_NARROW);
        }
        self.count(name.len() + value.len())?;
        // The two that frame a body: once each, not both, not in a trailer.
        let length = name.eq_ignore_ascii_case(b"content-length");
        if !length && !name.eq_ignore_ascii_case(b"transfer-encoding") {
            return Ok(());
        }
        if self.at == At::Trailer {
            return Err(400);
        }
        let value = value.trim_ascii_end();
        if length {
            let digits = !value.is_empty() && value.iter().all(u8::is_ascii_digit);
            let read = std::str::from_utf8(value).ok().filter(|_| digits);
            let read = read.and_then(|value| value.parse().ok()).ok_or(400u16)?;
            if self.head.length.replace(read).is_some() {
                return Err(400);
            }
        } else {
            if self.head.encoded {
                return Err(400);
            }
            self.head.encoded = true;
            let mut words = value.rsplit(|&byte| byte == b',').map(<[u8]>::trim_ascii);
            let chunked = |word: &[u8]| word.eq_ignore_ascii_case(b"chunked");
            self.head.chunked = words.next().is_some_and(chunked) && !words.any(chunked);
        }
        Ok(())
    }
}

/// The characters of a method, a header name and a chunk extension (RFC 9110's `token`).
fn is_token(byte: u8) -> bool {
    const TOKEN: [bool; 256] = {
        let mut token = [false; 256];
        let mut byte = 0;
        while byte < 128 {
            token[byte] = (byte as u8).is_ascii_alphanumeric();
            byte += 1;
        }
        let others = b"!#$%&'*+-.^_`|~";
        let mut at = 0;
        while at < others.len() {
            token[others[at] as usize] = true;
            at += 1;
        }
        token
    };
    TOKEN[byte as usize]
}

/// The method and target of a request line, if Node takes it. What is left out here (more
/// than one space, other versions) is hyper's to refuse.
fn request_line(line: &[u8]) -> Option<(&[u8], &[u8])> {
    let space = line.iter().position(|&byte| byte == b' ')?;
    let method = &line[..space];
    let rest = line[space..].trim_ascii_start();
    let end = rest
        .iter()
        .position(|&byte| byte == b' ')
        .unwrap_or(rest.len());
    let (target, version) = (&rest[..end], rest[end..].trim_ascii_start());
    let scheme = target.iter().position(|byte| !byte.is_ascii_alphabetic());
    let starts = method == b"CONNECT"
        || match scheme {
            Some(0) => matches!(target[0], b'/' | b'*'),
            Some(end) => target[end..].starts_with(b"://"),
            None => false,
        };
    let known = matches!(
        version,
        b"HTTP/1.1" | b"HTTP/1.0" | b"HTTP/2.0" | b"HTTP/0.9" | b""
    );
    (METHODS.contains(&method)
        && starts
        && known
        && target.iter().all(|byte| (0x21..0x7F).contains(byte)))
    .then_some((method, target))
}

/// `*( ";" name [ "=" ( token / quoted-string ) ] )` after a chunk's size.
fn extensions(mut text: &[u8]) -> bool {
    let word = |text: &[u8]| {
        text.iter()
            .position(|&byte| !is_token(byte))
            .unwrap_or(text.len())
    };
    while let Some(rest) = text.strip_prefix(b";") {
        let name = word(rest);
        if name == 0 {
            return false;
        }
        text = &rest[name..];
        if let Some(value) = text.strip_prefix(b"=") {
            text = match value.strip_prefix(b"\"") {
                None => &value[word(value)..],
                Some(quoted) => {
                    let mut escaped = false;
                    let end = quoted.iter().position(|&byte| {
                        let ends = byte == b'"' && !escaped;
                        escaped = byte == b'\\' && !escaped;
                        ends
                    });
                    match end {
                        Some(end) => &quoted[end + 1..],
                        None => return false,
                    }
                }
            };
        }
    }
    text.is_empty()
}

/// A connection's stream between the socket and hyper.
pub(crate) struct Connection {
    socket: TcpStream,
    gate: Gate,
    /// What the gate refused, until hyper has read all that came before.
    refused: Option<u16>,
    /// What came after a head hyper has no room for, and once there is room the bytes hyper
    /// gets first.
    held: Vec<u8>,
    ready: Vec<u8>,
    talk: Arc<Talk>,
    length: &'static Renamed,
    /// What is being written in place of hyper's bytes, and how much of it went out.
    renaming: Option<(Change, &'static [u8], usize)>,
}

impl Connection {
    pub(crate) fn new(socket: TcpStream, talk: Arc<Talk>, title_case: bool) -> Connection {
        Connection {
            socket,
            gate: Gate::new(),
            refused: None,
            held: Vec::new(),
            ready: Vec::new(),
            talk,
            length: if title_case { &TITLE_CASE } else { &LOWER_CASE },
            renaming: None,
        }
    }

    /// Lets `read` through the gate: how much of it hyper gets.
    fn admit(&mut self, read: &[u8]) -> usize {
        let Err((at, status)) = self.gate.follow(read) else {
            return read.len();
        };
        self.refused = Some(status);
        if status == TOO_NARROW {
            self.held = read[at..].to_vec();
        } else {
            self.talk.early.store(!self.gate.body, Ordering::Relaxed);
        }
        at
    }

    /// Once hyper stopped, with `unread` left of what it got: whether it stopped at a head
    /// with many headers, for a new hyper connection with room for them to go on with.
    pub(crate) fn widen(&mut self, unread: &[u8]) -> bool {
        if self.refused != Some(TOO_NARROW) {
            return false;
        }
        self.refused = None;
        self.gate.wide = true;
        self.ready = unread.to_vec();
        let mut held = std::mem::take(&mut self.held);
        held.truncate(self.admit(&held.clone()));
        self.ready.append(&mut held);
        true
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
        if !this.ready.is_empty() {
            let some = this.ready.len().min(buf.remaining());
            buf.put_slice(&this.ready[..some]);
            this.ready.drain(..some);
            return Poll::Ready(Ok(()));
        }
        if let Some(status) = this.refused {
            // hyper gives up a request when it sees the end before the service got it.
            let asked = this.talk.requests.load(Ordering::Relaxed);
            let waiting = this.talk.waiting.load(Ordering::Relaxed);
            if asked < this.gate.requests && !waiting {
                cx.waker().wake_by_ref();
                return Poll::Pending;
            }
            if status != TOO_NARROW {
                this.talk.refuse(status);
            } else if waiting {
                // hyper reads again after the answer.
                return Poll::Pending;
            }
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
        let admitted = this.admit(read);
        buf.set_filled(before + admitted);
        if admitted == 0 {
            // No bytes would be the end of the stream.
            return self.poll_read(cx, buf);
        }
        Poll::Ready(Ok(()))
    }
}

/// The header that stands for `Content-Length` on a 204 or 304 response, as long as
/// `Content-Length`, so renaming it changes no length; and both names as hyper writes
/// them, in title case (Express) or lower case (Fastify).
pub(crate) const LENGTH_MARKER: &str = "x-nu-zero-len0";
const TITLE_CASE: Renamed = Renamed {
    from: b"X-Nu-Zero-Len0: ",
    to: b"Content-Length: ",
};
const LOWER_CASE: Renamed = Renamed {
    from: b"x-nu-zero-len0: ",
    to: b"content-length: ",
};
const VERSION: Renamed = Renamed {
    from: b"HTTP/1.0 ",
    to: b"HTTP/1.1 ",
};
const CONTINUE: &[u8] = b"HTTP/1.1 100 Continue\r\n\r\n";

/// Bytes of hyper's and what goes out for them, of the same length.
struct Renamed {
    from: &'static [u8],
    to: &'static [u8],
}

/// Writes what hyper writes, with the [`Change`]s asked for; it looks at the bytes only
/// while there are any.
impl AsyncWrite for Connection {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        let this = &mut *self;
        if this.talk.changes.load(Ordering::Relaxed) == 0 {
            return Pin::new(&mut this.socket).poll_write(cx, buf);
        }
        loop {
            if let Some((change, text, sent)) = this.renaming {
                let n = ready!(Pin::new(&mut this.socket).poll_write(cx, &text[sent..]))?;
                this.renaming = (sent + n < text.len()).then_some((change, text, sent + n));
                if this.renaming.is_none() {
                    this.talk.changed(change);
                }
                if matches!(change, Change::Continue) {
                    continue;
                }
                return Poll::Ready(Ok(n));
            }
            if this.talk.changes(Change::Continue) {
                this.renaming = Some((Change::Continue, CONTINUE, 0));
                continue;
            }
            let next = [(Change::Version, &VERSION), (Change::Length, this.length)]
                .into_iter()
                .filter(|(change, _)| this.talk.changes(*change))
                .filter_map(|(change, renamed)| {
                    let at = buf
                        .windows(renamed.from.len())
                        .position(|window| window == renamed.from)?;
                    Some((at, change, renamed.to))
                })
                .min_by_key(|(at, ..)| *at);
            match next {
                Some((0, change, text)) => this.renaming = Some((change, text, 0)),
                // Up to it first, so that it starts a write of its own.
                Some((at, ..)) => return Pin::new(&mut this.socket).poll_write(cx, &buf[..at]),
                None => return Pin::new(&mut this.socket).poll_write(cx, buf),
            }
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
            (format!("{length}he\r\n{length}hello"), Some(400)),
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
