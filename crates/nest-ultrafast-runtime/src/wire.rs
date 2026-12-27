//! What Node's HTTP parser (llhttp) decides about a connection's bytes, in front of hyper.
//!
//! Node answers a request that breaks the protocol, or a body that ends early, itself: a
//! raw `400 Bad Request`, then the connection is closed, also after the request got its
//! answer. hyper reads leniently, and tells the service nothing about such a body but an
//! error. So the connection's stream follows the framing of what comes ([`Gate`]). hyper
//! gets a request's head, a chunk's size and a trailer once they are whole, without what
//! the application cannot see (chunk extensions, trailers); at the first byte Node refuses
//! it sees the end of the stream, and [`Connection::finish`] sends Node's answer.
//!
//! The socket belongs to the stream, not to hyper: while hyper waits for the application
//! it does not read, so the connection's task looks at the socket itself
//! ([`Connection::watch`]) and decides when the connection is over. No request has to
//! answer, and no body to be read, for a connection to end whose client is gone.
//!
//! What hyper writes otherwise than Node, the stream changes on its way out ([`Change`]).
//!
//! Where somebody listens for `upgrade` events ([`crate::ws`]), the gate also tells a
//! request that asks for one. hyper never gets it: for hyper the stream ends once the
//! answers in front of it are written, and the connection's task takes the socket
//! ([`Connection::upgraded`]). The gate has to know such a head anyway, since what comes
//! behind it is no HTTP.

use std::{
    io,
    ops::Range,
    pin::{Pin, pin},
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, AtomicU8, AtomicU16, AtomicU64, Ordering},
    },
    task::{Context, Poll, Waker, ready},
    time::{Duration, Instant},
};

use bytes::{Buf, Bytes, BytesMut};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, ReadBuf},
    net::TcpStream,
};

/// Node's `maxHeaderSize` (16 KiB): what it counts is the target, the names and values.
const MAX_HEADER_SIZE: usize = 16 * 1024;
/// The most header lines Node takes in a head, and in a trailer.
pub(crate) const MAX_HEADERS: usize = 1000;
/// The most hyper takes without a buffer of its own for them, which every request would
/// pay for: a connection gets one with the first head that has more ([`Connection::widen`]).
const FEW_HEADERS: usize = 100;
/// The most of a head that is held until it is whole, white space Node does not count
/// included; hyper's own buffer takes no more.
const MAX_HELD: usize = 400 * 1024;
/// How much is read while hyper does not: as much of a body nobody reads as Node keeps
/// before it stops reading the socket (`highWaterMark`).
const AHEAD: usize = 64 * 1024;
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

/// How long the rest of a body is still taken after the answer that closes the connection.
const LINGER: Duration = Duration::from_millis(500);
/// Node's `server.requestTimeout`: how long a request may take to arrive.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(300);
/// Node's `connectionsCheckingInterval`.
pub(crate) const CHECK_INTERVAL: Duration = Duration::from_secs(30);

/// What the connection's stream and the requests on it tell each other.
pub(crate) struct Talk {
    /// The status of Node's answer to bytes its parser refuses, or to a body that takes too
    /// long; 0 before.
    refused: AtomicU16,
    /// The refused bytes came with the head of the request being answered, before any of
    /// its body.
    early: AtomicBool,
    /// How many requests the service got.
    requests: AtomicU64,
    /// How many came whole.
    came: AtomicU64,
    /// So many of them came before the last event stream ended ([`Talk::queued`]).
    queued: AtomicU64,
    /// One waits for its answer.
    waiting: AtomicBool,
    /// It waits for the application: a timer, a database.
    parked: AtomicBool,
    /// The answer on its way is an event stream.
    streaming: AtomicBool,
    /// Nothing may follow the answer that was sent.
    silent: AtomicBool,
    /// The answer on its way closes the connection, but not for the requests behind it
    /// ([`Talk::close_after`]).
    closes: AtomicBool,
    /// Who has the request's body ([`Holder`]).
    body: AtomicU8,
    /// The client is gone, and the connection's task, which only the rest of a body keeps.
    is_gone: AtomicBool,
    gone: Mutex<Option<Waker>>,
    /// hyper waits for the socket.
    reading: AtomicBool,
    /// What the stream changes in what hyper writes ([`Change`]).
    changes: AtomicU8,
}

/// Where a request's body is.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Holder {
    /// There is none, or all of it was read, or nobody will.
    Nobody = 0,
    /// Nobody has asked for it yet.
    Unread = 1,
    /// It is being read to its end.
    Reader = 2,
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
    /// Header names that engine.io and socket.io write in another case.
    #[cfg(feature = "socketio")]
    CacheControl = 8,
    #[cfg(feature = "socketio")]
    ContentEncoding = 16,
    #[cfg(feature = "socketio")]
    XssProtection = 32,
    #[cfg(feature = "socketio")]
    Etag = 64,
}

#[cfg(feature = "socketio")]
impl Change {
    /// The change that writes the header's name as it is given, if hyper would not.
    pub(crate) fn of_name(name: &str) -> Option<Change> {
        match name {
            "cache-control" => Some(Change::CacheControl),
            "content-encoding" => Some(Change::ContentEncoding),
            "X-XSS-Protection" => Some(Change::XssProtection),
            "ETag" => Some(Change::Etag),
            _ => None,
        }
    }
}

impl Talk {
    pub(crate) fn new() -> Talk {
        Talk {
            refused: AtomicU16::new(0),
            early: AtomicBool::new(false),
            requests: AtomicU64::new(0),
            came: AtomicU64::new(0),
            queued: AtomicU64::new(0),
            waiting: AtomicBool::new(false),
            parked: AtomicBool::new(false),
            streaming: AtomicBool::new(false),
            silent: AtomicBool::new(false),
            closes: AtomicBool::new(false),
            body: AtomicU8::new(Holder::Nobody as u8),
            is_gone: AtomicBool::new(false),
            gone: Mutex::new(None),
            reading: AtomicBool::new(false),
            changes: AtomicU8::new(0),
        }
    }

    /// Who has the request's body now.
    pub(crate) fn body(&self, holder: Holder) {
        self.body.store(holder as u8, Ordering::SeqCst);
        if holder == Holder::Nobody && self.is_gone.load(Ordering::SeqCst) {
            let task = self.gone.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(task) = &*task {
                task.wake_by_ref();
            }
        }
    }

    fn held_by(&self, holder: Holder) -> bool {
        self.body.load(Ordering::SeqCst) == holder as u8
    }

    /// The client is gone: what is still written goes nowhere.
    pub(crate) fn is_gone(&self) -> bool {
        self.is_gone.load(Ordering::SeqCst)
    }

    /// Names the task to wake when nobody reads the body any more; whether it is the first.
    fn watched_by(&self, task: &Waker) -> bool {
        let mut gone = self.gone.lock().unwrap_or_else(PoisonError::into_inner);
        gone.replace(task.clone()).is_none()
    }

    /// A request arrived, whose answer [`Talk::answered`] ends.
    pub(crate) fn asked(&self) {
        self.requests.fetch_add(1, Ordering::Relaxed);
        self.waiting.store(true, Ordering::Relaxed);
    }

    pub(crate) fn answered(&self) {
        self.waiting.store(false, Ordering::Relaxed);
    }

    /// The request waits for the application, or no longer.
    pub(crate) fn park(&self, parked: bool) {
        self.parked.store(parked, Ordering::Relaxed);
    }

    pub(crate) fn stream(&self, streaming: bool) {
        self.streaming.store(streaming, Ordering::Relaxed);
        if !streaming {
            let came = self.came.load(Ordering::Relaxed);
            self.queued.store(came, Ordering::Relaxed);
        }
    }

    /// Whether the request being answered came while an event stream in front of it still
    /// ran. Node starts it then, so an answer that needs no waiting is older than the end
    /// of the stream.
    pub(crate) fn queued(&self) -> bool {
        self.requests.load(Ordering::Relaxed) <= self.queued.load(Ordering::Relaxed)
    }

    /// The server closes the connection with this answer. The requests that came behind it
    /// run all the same, since Node has started them; nobody gets their answers.
    pub(crate) fn close_after(&self) {
        self.closes.store(true, Ordering::Relaxed);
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

    /// Ends the connection with `status`, unless it ends with another one already.
    pub(crate) fn refuse(&self, status: u16) {
        let _ = self
            .refused
            .compare_exchange(0, status, Ordering::Relaxed, Ordering::Relaxed);
    }

    /// Ends the connection without an answer, or behind the one on its way.
    #[cfg(feature = "socketio")]
    pub(crate) fn cut(&self) {
        self.refuse(WITHOUT_A_WORD);
    }

    /// Whether Node gives up on the connection.
    pub(crate) fn refused(&self) -> bool {
        self.refused.load(Ordering::Relaxed) != 0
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
    /// `Upgrade` has a value, and `Connection` names it ([`Gate::hears_upgrades`]).
    upgrade: bool,
    asks_upgrade: bool,
}

/// The framing of a connection's requests, as strict as Node reads them.
struct Gate {
    at: At,
    head: Head,
    /// Where the line that has not ended starts in the bytes [`Gate::follow`] kept.
    line: usize,
    /// Some of the current request's body was handed on.
    body: bool,
    /// How many requests' heads were.
    requests: u64,
    /// hyper takes [`MAX_HEADERS`] on this connection.
    wide: bool,
    /// Somebody listens for `upgrade` events; else such a request is like any other.
    hears_upgrades: bool,
    /// The connection's last request came: after its body the bytes are no HTTP.
    upgraded: bool,
}

/// What [`Gate::follow`] says about some bytes.
#[derive(Default)]
struct Followed {
    /// So many of them may go on; the rest is a head, a chunk's size line or a trailer
    /// that is not whole, or refused.
    pass: usize,
    /// These hyper does not get: chunk extensions and trailers. All before `pass`.
    cuts: Vec<Range<usize>>,
    /// Here starts the connection's first head with more than [`FEW_HEADERS`].
    wide: Option<usize>,
    /// The status Node answers to what follows.
    refused: Option<u16>,
    /// What does not pass is the head of a request for an upgrade, which ends here.
    upgrade: Option<usize>,
}

impl Gate {
    fn new(hears_upgrades: bool) -> Gate {
        Gate {
            at: At::Head,
            head: Head::default(),
            line: 0,
            body: false,
            requests: 0,
            wide: false,
            hears_upgrades,
            upgraded: false,
        }
    }

    /// Whether the connection may end here, with nothing kept back.
    fn idle(&self) -> bool {
        self.at == At::Head && !self.head.request_line
    }

    /// Follows `bytes`, of which the first `known` are what the last call did not let pass.
    fn follow(&mut self, bytes: &[u8], known: usize) -> Followed {
        let mut followed = Followed::default();
        let mut at = known;
        let mut line = std::mem::take(&mut self.line);
        while at < bytes.len() {
            if self.upgraded && self.at == At::Head {
                return followed;
            }
            if let At::Length(left) | At::Chunk(left) = &mut self.at {
                let taken = (*left).min((bytes.len() - at) as u64);
                *left -= taken;
                self.body = true;
                if *left == 0 {
                    self.at = match self.at {
                        At::Length(_) => At::Head,
                        _ => At::ChunkEnd,
                    };
                }
                at += taken as usize;
                line = at;
                followed.pass = at;
                continue;
            }
            let end = bytes[at..].iter().position(|&byte| byte == b'\n');
            let end = end.map(|end| at + end + 1);
            // A line longer than any head: no need to wait for its end.
            let sofar = end.unwrap_or(bytes.len());
            if sofar - line > MAX_HEADER_SIZE + 1024 || sofar - followed.pass > MAX_HELD {
                followed.refused = Some(if self.at == At::Size { 413 } else { 431 });
                return followed;
            }
            let Some(end) = end else {
                followed.refused = self.early_line(&bytes[line..]).err();
                self.line = line - followed.pass;
                return followed;
            };
            let was = self.at;
            let (lines, text) = (self.head.lines, &bytes[line..end]);
            if let Err(status) = self.line(text) {
                followed.refused = Some(status);
                return followed;
            }
            if self.upgraded && was == At::Head {
                followed.upgrade = Some(end);
                return followed;
            }
            match was {
                At::Size => {
                    let digits = text.iter().position(|b| !b.is_ascii_hexdigit());
                    let cut = line + digits.unwrap_or(0)..end - 2;
                    if !cut.is_empty() {
                        followed.cuts.push(cut);
                    }
                }
                At::Trailer if self.at == At::Trailer => followed.cuts.push(line..end),
                // Its lines were counted until this one, the empty one, ended it.
                At::Head if lines > FEW_HEADERS && !self.head.request_line && !self.wide => {
                    self.wide = true;
                    followed.wide = Some(followed.pass);
                }
                _ => {}
            }
            at = end;
            line = end;
            if self.at != At::Head || !self.head.request_line {
                followed.pass = end;
            }
        }
        self.line = line - followed.pass;
        followed
    }

    /// The start of a line that no end can mend: a chunk size that is no number, a method
    /// that is none.
    fn early_line(&self, line: &[u8]) -> Result<(), u16> {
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
        self.upgraded = head.upgrade && head.asks_upgrade;
        if !self.upgraded {
            self.requests += 1;
        }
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
        self.count(name.len() + value.len())?;
        // The two that frame a body: once each, not both, not in a trailer.
        let length = name.eq_ignore_ascii_case(b"content-length");
        if !length && !name.eq_ignore_ascii_case(b"transfer-encoding") {
            if self.hears_upgrades {
                self.upgrade_header(name, value);
            }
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

    /// llhttp's two flags of an upgrade.
    fn upgrade_header(&mut self, name: &[u8], value: &[u8]) {
        if name.eq_ignore_ascii_case(b"upgrade") {
            self.head.upgrade |= !value.is_empty();
        } else if name.eq_ignore_ascii_case(b"connection") {
            self.head.asks_upgrade |= value
                .split(|&byte| byte == b',')
                .any(|word| word.trim_ascii().eq_ignore_ascii_case(b"upgrade"));
        }
    }
}

/// The characters of a method, a header name and a chunk extension (RFC 9110's `token`).
pub(crate) fn is_token(byte: u8) -> bool {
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

/// A connection's stream between the socket and hyper: hyper reads and writes one, the
/// connection's task keeps another.
#[derive(Clone)]
pub(crate) struct Connection {
    wire: Arc<Mutex<Wire>>,
    talk: Arc<Talk>,
}

struct Wire {
    /// `None` once the client is gone: then what is written goes nowhere.
    socket: Option<TcpStream>,
    /// The client closed its side.
    ended: bool,
    gate: Gate,
    /// The start of what the gate lets pass only whole.
    held: Vec<u8>,
    /// What hyper gets next, and where in it a head starts that it has no room for.
    ready: BytesMut,
    wide_from: Option<usize>,
    /// hyper was told that the stream ends, for a new one with more room.
    widens: bool,
    /// The request for an upgrade that came, and whether hyper was told that the stream
    /// ends, for it.
    upgrade: Option<Upgrade>,
    upgrades: bool,
    /// hyper waits for the client to take some of an answer.
    writing: bool,
    /// The server closes: the connection ends once it has nothing to answer.
    closing: bool,
    talk: Arc<Talk>,
    length: &'static Renamed,
    /// What is being written in place of hyper's bytes, and how much of it went out.
    renaming: Option<(Change, &'static [u8], usize)>,
}

/// A request for an upgrade: its head as it came, and the bytes that came behind it.
struct Upgrade {
    head: Vec<u8>,
    behind: Vec<u8>,
}

/// What [`Connection::upgraded`] hands over.
pub(crate) struct Upgraded {
    pub(crate) head: Vec<u8>,
    pub(crate) socket: TcpStream,
    /// The client closed its side already.
    pub(crate) ended: bool,
    /// What came with or behind the head, as far as it is read.
    pub(crate) behind: Bytes,
    pub(crate) body: UpgradeBody,
}

/// The body of a request for an upgrade, which nobody reads: Node 26 takes it out of what
/// the upgrade's socket gives (22 and 24 leave it in).
pub(crate) struct UpgradeBody {
    gate: Gate,
    held: Vec<u8>,
}

impl UpgradeBody {
    /// What of `bytes`, the next that came, is behind the body.
    pub(crate) fn skip(&mut self, bytes: Bytes) -> Bytes {
        if self.gate.at == At::Head {
            return bytes;
        }
        let known = self.held.len();
        self.held.extend_from_slice(&bytes);
        let followed = self.gate.follow(&self.held, known);
        if followed.refused.is_some() {
            // Node's socket gives nothing any more, and stays open.
            self.held.clear();
            self.gate.at = At::Length(u64::MAX);
            return Bytes::new();
        }
        self.held.drain(..followed.pass);
        if self.gate.at == At::Head {
            return std::mem::take(&mut self.held).into();
        }
        Bytes::new()
    }
}

impl Connection {
    /// `hears_upgrades`: the caller asks for [`Connection::upgraded`].
    pub(crate) fn new(
        socket: TcpStream,
        talk: Arc<Talk>,
        title_case: bool,
        hears_upgrades: bool,
    ) -> Connection {
        let wire = Wire {
            socket: Some(socket),
            ended: false,
            gate: Gate::new(hears_upgrades),
            held: Vec::new(),
            ready: BytesMut::new(),
            wide_from: None,
            widens: false,
            upgrade: None,
            upgrades: false,
            writing: false,
            closing: false,
            talk: Arc::clone(&talk),
            length: if title_case { &TITLE_CASE } else { &LOWER_CASE },
            renaming: None,
        };
        Connection {
            wire: Arc::new(Mutex::new(wire)),
            talk,
        }
    }

    fn wire(&self) -> MutexGuard<'_, Wire> {
        self.wire.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Once hyper cannot go on: ready when the connection is over, whatever hyper or the
    /// application still wait for.
    ///
    /// hyper itself looks at the socket only when it wants more of a request. Otherwise the
    /// task reads on here, so it hears of a client that leaves or breaks the protocol.
    pub(crate) fn watch(&self, cx: &mut Context<'_>) -> Poll<()> {
        let talk = &self.talk;
        // hyper waits for the socket, or reads again when a body's reader took what there is.
        if talk.reading.swap(false, Ordering::Relaxed)
            || talk.held_by(Holder::Reader) && !talk.refused() && !talk.is_gone()
        {
            return Poll::Pending;
        }
        self.wire().watch(cx)
    }

    /// `server.close()`: the connection ends once every request that came is answered.
    pub(crate) fn close(&self) {
        self.wire().closing = true;
    }

    /// Once hyper stopped: whether it did for a head with many headers, which a new hyper
    /// connection with room for them goes on with.
    pub(crate) fn widen(&self) -> bool {
        let mut wire = self.wire();
        if std::mem::take(&mut wire.widens) {
            wire.wide_from = None;
            return true;
        }
        false
    }

    /// Once hyper stopped: the request for an upgrade it stopped for, with the socket,
    /// which is the caller's from now on. Every answer in front of it is written.
    pub(crate) fn upgraded(&self) -> Option<Upgraded> {
        let mut wire = self.wire();
        if !wire.upgrades {
            return None;
        }
        let Upgrade { head, behind } = wire.upgrade.take()?;
        let mut body = UpgradeBody {
            gate: std::mem::replace(&mut wire.gate, Gate::new(false)),
            held: Vec::new(),
        };
        Some(Upgraded {
            head,
            socket: wire.socket.take()?,
            ended: wire.ended,
            behind: body.skip(behind.into()),
            body,
        })
    }

    /// Once hyper stopped, with `unread` left of what it read: whether requests came behind
    /// an answer that closed the connection ([`Talk::close_after`]). The client gets the
    /// close now, and a new hyper connection goes on with them.
    pub(crate) async fn runs_on(&self, unread: &[u8]) -> bool {
        if !self.talk.closes.swap(false, Ordering::Relaxed)
            || unread.is_empty() && self.wire().ready.is_empty()
        {
            return false;
        }
        self.clone().finish(None).await;
        let mut wire = self.wire();
        let mut ready = BytesMut::from(unread);
        ready.extend_from_slice(&wire.ready);
        wire.ready = ready;
        wire.wide_from = wire.wide_from.map(|from| from + unread.len());
        wire.leave();
        true
    }

    /// Whether the body that arrives takes longer than Node's `server.requestTimeout`: Node
    /// answers 408 then. Asked every [`CHECK_INTERVAL`], as Node does; `slow` is the request
    /// whose body was still arriving at the last check, and since when, so that requests
    /// need no clock.
    pub(crate) fn timed_out(&self, slow: &mut Option<(u64, Instant)>) -> bool {
        let wire = self.wire();
        if wire.gate.at == At::Head || wire.gate.upgraded {
            *slow = None;
            return false;
        }
        let request = wire.gate.requests;
        let since = match *slow {
            Some((seen, since)) if seen == request => since,
            _ => slow.insert((request, Instant::now())).1,
        };
        // Checks come a few milliseconds early or late.
        let late = since.elapsed() + Duration::from_secs(1) >= REQUEST_TIMEOUT;
        if late {
            wire.talk.refuse(408);
        }
        late
    }

    /// The status of the answer to send before the connection is closed, if any: none while
    /// an answer is on its way whose head is out.
    pub(crate) fn last_word(&self) -> Option<u16> {
        let talk = &self.talk;
        let status = talk.refused.load(Ordering::Relaxed);
        let silent = talk.silent.load(Ordering::Relaxed)
            || talk.streaming.load(Ordering::Relaxed)
            || self.wire().writing;
        (status > WITHOUT_A_WORD && !silent).then_some(status)
    }

    /// Closes the socket, after Node's `answer` to what it refuses.
    pub(crate) async fn finish(self, answer: Option<Vec<u8>>) {
        let (socket, sends) = {
            let mut wire = self.wire();
            let sends = wire.gate.at != At::Head && !wire.ended && !wire.closing;
            (wire.socket.take(), sends)
        };
        let Some(mut socket) = socket else { return };
        if let Some(answer) = answer {
            // Not waited for: a client that does not read gets no answer.
            let _ = socket.try_write(&answer);
        }
        if socket.shutdown().await.is_err() || !sends {
            return;
        }
        // The system resets a connection closed with unread bytes, and a client still
        // sending its body may then lose the answer.
        let _ = tokio::time::timeout(LINGER, async {
            let mut dropped = vec![0; 16 * 1024];
            while matches!(socket.read(&mut dropped).await, Ok(1..)) {}
        })
        .await;
    }
}

impl Wire {
    fn watch(&mut self, cx: &mut Context<'_>) -> Poll<()> {
        loop {
            let talk = &self.talk;
            // The answer waits for the application. One that waits for its body does not: it
            // gets the body, or hyper tells it that the body broke off.
            let parked =
                talk.parked.load(Ordering::Relaxed) || talk.streaming.load(Ordering::Relaxed);
            if talk.refused() && (parked || self.writing) {
                return Poll::Ready(());
            }
            // Node ends its side with the client's: what is written later goes nowhere.
            if self.ended && self.socket.is_some() && parked && !talk.held_by(Holder::Reader) {
                self.leave();
            }
            if self.socket.is_none() {
                if self.talk.watched_by(cx.waker()) {
                    // An event stream ends now.
                    cx.waker().wake_by_ref();
                }
                // Node started every request that came. The handlers of those here run
                // without the connection, but for one that waits for its body or its turn.
                let started = self.talk.requests.load(Ordering::Relaxed) >= self.gate.requests
                    && (parked || !self.talk.waiting.load(Ordering::Relaxed));
                let reads = self.talk.held_by(Holder::Reader)
                    || self.talk.held_by(Holder::Unread) && self.gate.at == At::Head;
                return if self.closing || started && !reads {
                    Poll::Ready(())
                } else {
                    Poll::Pending
                };
            }
            if self.ended
                || self.talk.refused()
                || self.talk.held_by(Holder::Reader)
                || self.ready.len() >= AHEAD
                || (self.upgrade.as_ref()).is_some_and(|upgrade| upgrade.behind.len() >= AHEAD)
            {
                return Poll::Pending;
            }
            ready!(self.read_ahead(cx));
        }
    }

    /// Reads what the socket has into `ready`.
    fn read_ahead(&mut self, cx: &mut Context<'_>) -> Poll<()> {
        let Some(socket) = &mut self.socket else {
            return Poll::Ready(());
        };
        // No buffer before there is something to read.
        if ready!(socket.poll_read_ready(cx)).is_err() {
            self.leave();
            return Poll::Ready(());
        }
        let mut read = BytesMut::with_capacity(8 * 1024);
        match ready!(pin!(socket.read_buf(&mut read)).poll(cx)) {
            Ok(0) => self.end(),
            Ok(_) => self.keep(&read),
            Err(_) => self.leave(),
        }
        Poll::Ready(())
    }

    /// The client closed its side: `parser.finish()`.
    fn end(&mut self) {
        self.ended = true;
        if !self.gate.upgraded && (!self.gate.idle() || !self.held.is_empty()) {
            self.talk.refuse(400);
        }
    }

    /// The client is gone, or gets no more: the socket is free.
    fn leave(&mut self) {
        self.ended = true;
        self.socket = None;
        self.talk.is_gone.store(true, Ordering::SeqCst);
    }

    /// Lets `read` through the gate, right to hyper: how much of it hyper gets, the rest
    /// is kept.
    fn admit(&mut self, read: &mut [u8]) -> usize {
        if !self.held.is_empty() || self.upgrade.is_some() {
            self.keep(read);
            return 0;
        }
        let followed = self.follow(read, 0);
        let Some(wide) = followed.wide else {
            return followed.pass;
        };
        self.ready.extend_from_slice(&read[wide..followed.pass]);
        self.wide_from = Some(0);
        wide
    }

    /// Lets `read` through the gate for hyper to get later.
    fn keep(&mut self, read: &[u8]) {
        if let Some(upgrade) = &mut self.upgrade {
            upgrade.behind.extend_from_slice(read);
            return;
        }
        let known = self.held.len();
        let mut bytes = std::mem::take(&mut self.held);
        bytes.extend_from_slice(read);
        let followed = self.follow(&mut bytes, known);
        if let Some(wide) = followed.wide {
            self.wide_from = Some(self.ready.len() + wide);
        }
        self.ready.extend_from_slice(&bytes[..followed.pass]);
    }

    /// Follows `bytes` and holds what may not pass yet; `pass` and `wide` are those of the
    /// bytes without what is cut out of them.
    fn follow(&mut self, bytes: &mut [u8], known: usize) -> Followed {
        let mut followed = self.gate.follow(bytes, known);
        let whole = self.gate.requests - u64::from(self.gate.at != At::Head && !self.gate.upgraded);
        self.talk.came.store(whole, Ordering::Relaxed);
        if let Some(status) = followed.refused {
            self.talk.refuse(status);
            self.talk.early.store(!self.gate.body, Ordering::Relaxed);
        } else if let Some(end) = followed.upgrade {
            self.upgrade = Some(Upgrade {
                head: bytes[followed.pass..end].to_vec(),
                behind: bytes[end..].to_vec(),
            });
        } else {
            self.held.extend_from_slice(&bytes[followed.pass..]);
        }
        let (mut from, mut to) = (0, 0);
        let end = followed.pass..followed.pass;
        for cut in followed.cuts.drain(..).chain([end]) {
            bytes.copy_within(from..cut.start, to);
            if let Some(wide) = followed
                .wide
                .filter(|wide| (from..cut.start).contains(wide))
            {
                followed.wide = Some(wide - from + to);
            }
            to += cut.start - from;
            from = cut.end;
        }
        followed.pass = to;
        followed
    }

    fn poll_read(&mut self, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        loop {
            let some = self.wide_from.unwrap_or(self.ready.len());
            if some > 0 {
                let some = some.min(buf.remaining());
                buf.put_slice(&self.ready[..some]);
                self.ready.advance(some);
                self.wide_from = self.wide_from.map(|from| from - some);
                if self.ready.is_empty() {
                    self.ready = BytesMut::new();
                }
                return Poll::Ready(Ok(()));
            }
            let idle = self.gate.idle() && self.held.is_empty();
            let over = self.ended || self.talk.refused() || self.closing && idle;
            if over || self.wide_from.is_some() || self.upgrade.is_some() {
                if self.writing {
                    // hyper forgets what it has not written once the stream ends; the
                    // socket wakes it.
                    return Poll::Pending;
                }
                self.widens = self.wide_from.is_some();
                self.upgrades = !self.widens && self.upgrade.is_some();
                return Poll::Ready(Ok(()));
            }
            let before = buf.filled().len();
            let Some(socket) = &mut self.socket else {
                return Poll::Ready(Ok(()));
            };
            match Pin::new(socket).poll_read(cx, buf) {
                Poll::Pending => {
                    self.talk.reading.store(true, Ordering::Relaxed);
                    return Poll::Pending;
                }
                Poll::Ready(Err(_)) => self.leave(),
                Poll::Ready(Ok(())) if buf.filled().len() == before => self.end(),
                Poll::Ready(Ok(())) => {
                    let admitted = self.admit(&mut buf.filled_mut()[before..]);
                    buf.set_filled(before + admitted);
                    if admitted > 0 {
                        return Poll::Ready(Ok(()));
                    }
                }
            }
        }
    }

    /// Writes to the socket; a client that is gone takes everything.
    fn send(&mut self, cx: &mut Context<'_>, bytes: &[u8]) -> Poll<usize> {
        let Some(socket) = &mut self.socket else {
            return Poll::Ready(bytes.len());
        };
        let written = Pin::new(socket).poll_write(cx, bytes);
        self.writing = written.is_pending();
        Poll::Ready(match ready!(written) {
            Ok(written) => written,
            Err(_) => {
                self.leave();
                bytes.len()
            }
        })
    }
}

impl AsyncRead for Connection {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        self.wire().poll_read(cx, buf)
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
/// What [`Change::of_name`] stands for.
#[cfg(not(feature = "socketio"))]
const NAMES: [(Change, &Renamed); 0] = [];
#[cfg(feature = "socketio")]
const NAMES: [(Change, &Renamed); 4] = [
    (
        Change::Etag,
        &Renamed {
            from: b"\r\nEtag: ",
            to: b"\r\nETag: ",
        },
    ),
    (
        Change::CacheControl,
        &Renamed {
            from: b"\r\nCache-Control: ",
            to: b"\r\ncache-control: ",
        },
    ),
    (
        Change::ContentEncoding,
        &Renamed {
            from: b"\r\nContent-Encoding: ",
            to: b"\r\ncontent-encoding: ",
        },
    ),
    (
        Change::XssProtection,
        &Renamed {
            from: b"\r\nX-Xss-Protection: ",
            to: b"\r\nX-XSS-Protection: ",
        },
    ),
];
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
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        let this = &mut *self.wire();
        if this.talk.changes.load(Ordering::Relaxed) == 0 {
            return this.send(cx, buf).map(Ok);
        }
        loop {
            if let Some((change, text, sent)) = this.renaming {
                let n = ready!(this.send(cx, &text[sent..]));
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
                .chain(NAMES)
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
                Some((at, ..)) => return this.send(cx, &buf[..at]).map(Ok),
                None => return this.send(cx, buf).map(Ok),
            }
        }
    }

    /// A TCP socket has nothing to flush.
    fn poll_flush(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Ready(Ok(()))
    }

    /// [`Connection::finish`] closes the socket.
    fn poll_shutdown(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Ready(Ok(()))
    }
}

#[cfg(test)]
mod tests {
    use super::{Gate, UpgradeBody};

    /// Where the gate refuses `text` when it arrives in pieces of `size` bytes.
    fn refused(text: &str, size: usize) -> Option<u16> {
        let mut gate = Gate::new(true);
        let mut held = Vec::new();
        for piece in text.as_bytes().chunks(size) {
            let known = held.len();
            held.extend_from_slice(piece);
            let followed = gate.follow(&held, known);
            if followed.refused.is_some() {
                return followed.refused;
            }
            held.drain(..followed.pass);
        }
        (!gate.idle() || !held.is_empty()).then_some(0)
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

    const ASKS: &str = "GET /ws HTTP/1.1\r\nHost: a\r\nConnection: Upgrade\r\nUpgrade: x\r\n";

    /// What the gate lets pass, the head of the request for an upgrade, and what comes
    /// behind that request.
    fn upgrade(text: &str, size: usize) -> Option<(usize, String, String)> {
        let mut gate = Gate::new(true);
        let (mut held, mut passed) = (Vec::new(), 0);
        let mut pieces = text.as_bytes().chunks(size);
        let (head, first) = loop {
            let known = held.len();
            held.extend_from_slice(pieces.next()?);
            let followed = gate.follow(&held, known);
            assert_eq!(followed.refused, None, "{text:?} by {size}");
            passed += followed.pass;
            held.drain(..followed.pass);
            if let Some(end) = followed.upgrade {
                let first = held.split_off(end - followed.pass);
                break (held, first);
            }
        };
        let held = Vec::new();
        let mut body = UpgradeBody { gate, held };
        let mut behind = body.skip(first.into()).to_vec();
        for piece in pieces {
            behind.extend(body.skip(piece.to_vec().into()));
        }
        let text = |bytes| String::from_utf8(bytes).unwrap();
        Some((passed, text(head), text(behind)))
    }

    #[test]
    fn an_upgrade_ends_the_http_of_a_connection() {
        let before = "GET /q HTTP/1.1\r\nHost: a\r\n\r\n";
        let frames = "\n\r\n GET / HTTP/1.1\r\n\r\n";
        let bodies = [
            ("", ""),
            ("Content-Length: 0\r\n", ""),
            ("Content-Length: 5\r\n", "a\r\n\r\n"),
            (
                "Transfer-Encoding: chunked\r\n",
                "2;x=y\r\n\r\n\r\n0\r\nT: 1\r\n\r\n",
            ),
        ];
        for (header, body) in bodies {
            for before in ["", "\r\n", before] {
                let head = format!("{ASKS}{header}\r\n");
                let text = format!("{before}{head}{body}{frames}");
                for size in 1..=text.len() {
                    let expected = (before.len(), head.clone(), frames.to_owned());
                    assert_eq!(upgrade(&text, size), Some(expected), "{text:?} by {size}");
                }
            }
        }
    }

    /// The values of `Connection` and `Upgrade` that Node 22, 24 and 26 take for one
    /// (measured with an `upgrade` listener on `http.Server`).
    #[test]
    fn which_requests_ask_for_an_upgrade() {
        let asks = |connection: &str, upgrade: &str| {
            let head = format!(
                "GET / HTTP/1.1\r\nHost: a\r\nConnection: {connection}\r\nUpgrade: {upgrade}\r\n\r\n"
            );
            upgrade_head(&head)
        };
        for connection in [
            "upgrade",
            "UPGRADE",
            "close, upgrade",
            "keep-alive,\tUpgrade",
            "upgrade \t",
            "upgrade\t,x",
            "upgrade, x",
            ",upgrade",
            ", ,upgrade",
            "upgrade x, upgrade",
            "\t upgrade",
            "upgrade,",
        ] {
            assert!(asks(connection, "x"), "{connection:?}");
        }
        for connection in [
            "",
            "upgradex",
            "x upgrade",
            "x, upgradex",
            "upgrade x",
            "upgrade x, y",
            "\"upgrade\"",
            "close upgrade",
            "upgrade;q=1",
            "upgrad",
        ] {
            assert!(!asks(connection, "x"), "{connection:?}");
        }
        assert!(!asks("upgrade", ""));
        assert!(!asks("upgrade", "  "));
        // On two lines, in any order.
        assert!(asks("keep-alive\r\nConnection: upgrade", "x"));
        assert!(asks("upgrade\r\nConnection: keep-alive", "x"));
        assert!(!upgrade_head(
            "GET / HTTP/1.1\r\nHost: a\r\nUpgrade: x\r\n\r\n"
        ));
    }

    fn upgrade_head(head: &str) -> bool {
        Gate::new(true).follow(head.as_bytes(), 0).upgrade.is_some()
    }

    #[test]
    fn without_a_listener_an_upgrade_is_a_request() {
        let mut gate = Gate::new(false);
        let text = format!("{ASKS}\r\n");
        let followed = gate.follow(text.as_bytes(), 0);
        assert_eq!((followed.pass, followed.upgrade), (text.len(), None));
        assert_eq!(gate.requests, 1);
    }
}
