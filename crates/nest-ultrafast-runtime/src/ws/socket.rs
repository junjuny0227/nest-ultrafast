//! A client's connection: ws's `WebSocket` on a server (`lib/websocket.js`) over the raw
//! socket, with what `WsAdapter` adds to it: when reading pauses, and the limit on what is
//! queued for a client.
//!
//! [`Client`] is what application code holds. Its state is behind a lock of its own that is
//! never held while other code runs, so every method may be called from anywhere; what
//! JavaScript can observe happens under the realm. Its task ([`run`]) waits for the socket
//! and the timers, and gives what comes to the application in *turns*, as Node's event loop
//! does: one chunk read from the socket, with every frame it makes whole, then the
//! microtasks.

use std::{
    collections::VecDeque,
    future::poll_fn,
    io::{self, IoSlice},
    pin::Pin,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, AtomicU8, Ordering},
    },
    task::{Context, Poll, Wake, Waker, ready},
    time::Duration,
};

use bytes::Bytes;
use tokio::{
    io::{AsyncRead, AsyncWrite, ReadBuf},
    net::TcpStream,
    time::Instant,
};

use crate::{
    exception,
    express::RequestHead,
    js::{self, JsString, Value, node, run_microtasks},
    realm,
    wire::UpgradeBody,
};

use super::{
    Report, Server,
    events::{Heard, Listeners, On},
    frames::{self, Event, Message, ProtocolError, Receiver},
};

/// What libuv reads at most at a time: one chunk, one turn.
const CHUNK: usize = 64 * 1024;
/// How much is read of a paused client (`highWaterMark` of Node's socket).
const AHEAD: usize = 64 * 1024;
/// ws's `maxPendingAutoPongs`.
const MAX_PENDING_PONGS: usize = 60;
/// `SEND_BUFFER_HIGH_WATER_MARK` of the adapter: reading stops while more waits.
const HIGH_WATER_MARK: usize = 1024 * 1024;
/// `PAUSED_CLIENT_PING_INTERVAL` of the adapter.
const PAUSED_PING: Duration = Duration::from_secs(5);

/// `client.readyState`; a client is made open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadyState {
    Open = 1,
    Closing = 2,
    Closed = 3,
}

/// What `client.send()` takes: a string is a text frame, bytes are a binary one.
#[derive(Clone, Copy, Debug)]
pub enum Data<'a> {
    Text(&'a JsString),
    Binary(&'a [u8]),
}

/// The options of `client.send(data, options)`.
#[derive(Clone, Copy, Debug)]
pub struct SendOptions {
    /// Another opcode than that of `data`.
    pub binary: Option<bool>,
    /// The last piece of a message.
    pub fin: bool,
}

impl Default for SendOptions {
    fn default() -> Self {
        SendOptions {
            binary: None,
            fin: true,
        }
    }
}

/// The frames of `client.ping(data)` and `client.pong(data)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    Ping,
    Pong,
}

/// The callback of a write, called with whether it was written.
type Callback = Box<dyn FnOnce(bool) + Send>;

/// What `client.close(code, reason)` throws.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloseError {
    /// `TypeError`
    Code,
    /// `RangeError`
    Reason,
}

impl CloseError {
    pub fn message(self) -> &'static str {
        match self {
            CloseError::Code => "First argument must be a valid error code number",
            CloseError::Reason => "The message must not be greater than 123 bytes",
        }
    }
}

/// A connected client (`ws.WebSocket`).
pub struct Client {
    server: Arc<Server>,
    protocol: String,
    state: Mutex<State>,
    pub(super) listeners: Mutex<Listeners>,
    /// Whether a listener was ever added.
    pub(super) heard: AtomicBool,
}

struct State {
    ready: ReadyState,
    /// `None` once the socket is destroyed.
    socket: Option<TcpStream>,
    out: Out,
    /// The bytes given to `send()` after the client was closing, which ws counts for ever.
    unsent: usize,
    /// `send(data, { fin: false })`: the message goes on.
    in_pieces: bool,
    /// `socket.end()` was called, and the end is sent.
    ends: bool,
    end_sent: bool,
    /// The client closed its side.
    ended: bool,
    /// Read of a paused client, chunk by chunk.
    ahead: VecDeque<Bytes>,
    receiver: Receiver,
    /// The receiver is done, after a close frame or an error: what comes is dropped.
    deaf: bool,
    failed: bool,
    close_code: u16,
    close_reason: Vec<u8>,
    close_received: bool,
    close_sent: bool,
    close_timer: Option<Instant>,
    /// Pongs the system did not take yet, or took in this turn: ws hears of a write only
    /// after the code that runs.
    pongs: usize,
    pongs_taken: usize,
    /// The adapter's `pendingReplies`, its `isBacklogged` of every gateway together, and
    /// `isProbingSendBuffer`.
    replies: usize,
    backlogs: usize,
    probing: bool,
    paused: bool,
    /// The client goes on, and [`Client::flow`] is to give what waits in `ahead`: the
    /// socket's task must not take it, whose turn comes behind the timers that are due.
    flowing: bool,
    ping_timer: Option<Instant>,
    task: Option<Waker>,
    /// While something waits to be written.
    sides: Option<Sides>,
    /// The system reported the reading side first: it has its turn first.
    reads_first: bool,
    /// Writing failed, and ws has not heard of it: the client still counts as open.
    broken: bool,
    /// The end of the connection is on its way ([`Client::gone`]).
    leaving: bool,
    /// The callbacks of the frames marked [`Written::Told`] that are not written, in order.
    callbacks: VecDeque<Callback>,
    /// Those that are to run.
    told: Vec<(Callback, bool)>,
}

/// What Node's socket holds of what was written to it.
#[derive(Default)]
struct Out {
    /// Given to the system in one go: it counts as a whole until all of it is taken.
    flight: Batch,
    /// How much of its first frame is taken.
    taken: usize,
    /// Written meanwhile.
    waiting: Batch,
}

#[derive(Default)]
struct Batch {
    frames: VecDeque<Vec<u8>>,
    /// `writableLength`: bytes, but a string counts as its `length`.
    counted: usize,
    done: Vec<Written>,
}

/// Who wants to know when a frame is written.
#[derive(Clone, Copy, PartialEq)]
enum Written {
    Nobody,
    Pong,
    Reply,
    Close,
    Probe,
    /// Whoever gave the first of [`State::callbacks`].
    Told,
}

/// What a client's task waited for.
enum Woken {
    /// Chunks from the socket: more than one were read ahead.
    Read(Vec<Bytes>),
    Ended,
    /// The socket is destroyed.
    Gone,
    /// There is another timer to wait for.
    Timer,
    /// A frame with a callback is written, or will never be.
    Told,
}

/// The two sides of a socket.
#[derive(Clone, Copy)]
enum Side {
    Reading = 1,
    Writing = 2,
}

/// Wakes a client's task for one side of its socket, and keeps which side was first. When
/// a client resets its connection, libuv reads or writes first, and fails there, in the
/// order in which the system reports the two: epoll both at once, and then libuv reads
/// first; kqueue one by one, and the writing side came first. tokio wakes in the same
/// order.
struct Sides {
    first: Arc<AtomicU8>,
    task: Waker,
    reading: Waker,
    writing: Waker,
}

struct SideWaker {
    side: Side,
    first: Arc<AtomicU8>,
    task: Waker,
}

impl Wake for SideWaker {
    fn wake(self: Arc<Self>) {
        let (side, order) = (self.side as u8, Ordering::AcqRel);
        let _ = self
            .first
            .compare_exchange(0, side, order, Ordering::Relaxed);
        self.task.wake_by_ref();
    }
}

impl Sides {
    fn new(task: &Waker) -> Sides {
        let first = Arc::new(AtomicU8::new(0));
        let waker = |side| {
            Waker::from(Arc::new(SideWaker {
                side,
                first: Arc::clone(&first),
                task: task.clone(),
            }))
        };
        Sides {
            reading: waker(Side::Reading),
            writing: waker(Side::Writing),
            task: task.clone(),
            first,
        }
    }
}

/// The messages of one read from the socket, in order; what the adapter's filters let
/// through. While they are taken, the frames between them get their answers.
pub struct Batched<'a> {
    client: &'a Arc<Client>,
    events: std::vec::IntoIter<Event>,
    /// The listeners behind Nest's own, for the message that is out.
    late: Option<Heard>,
}

impl Iterator for Batched<'_> {
    type Item = Message;

    fn next(&mut self) -> Option<Message> {
        let client = self.client;
        if let Some(late) = self.late.take() {
            late.late(client);
        }
        loop {
            // A listener threw, which ends the process: in Node nobody hears of more.
            if crate::boot::exiting().is_some() {
                return None;
            }
            match self.events.next()? {
                Event::Message(message) => {
                    let mut heard = client.hears(On::Message, || {
                        let data = node::buffer(message.data.clone());
                        vec![data, Value::Bool(message.binary)]
                    });
                    if let Some(heard) = &mut heard {
                        heard.early(client);
                    }
                    if crate::boot::exiting().is_some() {
                        return None;
                    }
                    if client.takes_messages() {
                        self.late = heard;
                        return Some(message);
                    }
                    if let Some(heard) = heard {
                        heard.late(client);
                    }
                }
                Event::Ping(data) => {
                    client.state().pinged(&data, &client.server);
                    client.emit(On::Ping, || vec![node::buffer(data)]);
                }
                Event::Pong(data) => client.emit(On::Pong, || vec![node::buffer(data)]),
                Event::Close(code, reason) => {
                    client.state().concluded(code, reason, &client.server);
                }
            }
        }
    }
}

impl Client {
    /// `ended`: the client closed its side already.
    pub(super) fn new(
        server: Arc<Server>,
        socket: TcpStream,
        protocol: String,
        ended: bool,
    ) -> Arc<Client> {
        // Else small answers wait for one another; a socket that is gone fails later.
        let _ = socket.set_nodelay(true);
        let receiver = Receiver::new(server.options.max_payload, server.max_chunks);
        Arc::new(Client {
            server,
            protocol,
            state: Mutex::new(State {
                ready: ReadyState::Open,
                socket: Some(socket),
                out: Out::default(),
                unsent: 0,
                in_pieces: false,
                ends: false,
                end_sent: false,
                ended,
                ahead: VecDeque::new(),
                receiver,
                deaf: false,
                failed: false,
                close_code: 1006,
                close_reason: Vec::new(),
                close_received: false,
                close_sent: false,
                close_timer: None,
                pongs: 0,
                pongs_taken: 0,
                replies: 0,
                backlogs: 0,
                probing: false,
                paused: false,
                flowing: false,
                ping_timer: None,
                task: None,
                sides: None,
                reads_first: false,
                broken: false,
                leaving: false,
                callbacks: VecDeque::new(),
                told: Vec::new(),
            }),
            listeners: Mutex::default(),
            heard: AtomicBool::new(false),
        })
    }

    /// The client's first turn: `head` answers `request`, and `behind` came with it.
    pub(super) fn connect(self: &Arc<Self>, request: &RequestHead, head: String, behind: Bytes) {
        self.state().write(head.into_bytes(), None, Written::Nobody);
        self.server.remember(self);
        self.server.gateway.connected(self, request);
        self.bound();
        self.turn(Some(behind).filter(|behind| !behind.is_empty()));
    }

    /// `client.emit()` of an event Nest does not listen to.
    fn emit(self: &Arc<Self>, event: On, args: impl FnOnce() -> Vec<Value>) {
        if let Some(heard) = self.hears(event, args) {
            heard.late(self);
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The server the client is connected to.
    pub fn server(&self) -> &Arc<Server> {
        &self.server
    }

    /// `client.protocol`: the subprotocol, or an empty string.
    pub fn protocol(&self) -> &str {
        &self.protocol
    }

    /// `client.readyState`
    pub fn ready_state(&self) -> ReadyState {
        self.state().ready
    }

    /// `client.bufferedAmount`
    pub fn buffered_amount(&self) -> usize {
        self.state().buffered()
    }

    /// `client.isPaused`
    pub fn is_paused(&self) -> bool {
        self.state().paused
    }

    /// `client.send(data)`
    pub fn send(&self, data: Data<'_>) {
        self.send_with(data, SendOptions::default());
    }

    /// `client.send(data, options)`
    pub fn send_with(&self, data: Data<'_>, options: SendOptions) {
        self.state().send(data, options, Written::Nobody);
    }

    /// `client.send(data, options, callback)`
    pub fn send_then(
        self: &Arc<Self>,
        data: Data<'_>,
        options: SendOptions,
        callback: impl FnOnce(bool) + Send + 'static,
    ) {
        self.then(Box::new(callback), |state| {
            state.send(data, options, Written::Told);
        });
    }

    /// `client.ping(data)` and `client.pong(data)`. The caller has checked the length.
    pub fn control(&self, control: Control, data: &[u8]) {
        self.state().control(control, data, Written::Nobody);
    }

    /// The same with a callback.
    pub fn control_then(
        self: &Arc<Self>,
        control: Control,
        data: &[u8],
        callback: impl FnOnce(bool) + Send + 'static,
    ) {
        self.then(Box::new(callback), |state| {
            state.control(control, data, Written::Told);
        });
    }

    /// `client.send(data, callback)`, `data` as a frame of [`super::frame`]: with `tells`
    /// the callback is [`super::Gateway::transmitted`].
    #[cfg(feature = "socketio")]
    pub(crate) fn transmit(self: &Arc<Self>, frame: Vec<u8>, tells: bool) {
        let send = |state: &mut State, done| {
            if state.ready == ReadyState::Open {
                state.write(frame, None, done);
            } else {
                state.unsent += frame.len();
            }
        };
        if !tells {
            return send(&mut self.state(), Written::Nobody);
        }
        let client = Arc::downgrade(self);
        let callback = move |written| {
            let client = client.upgrade();
            // (Its `close` event says that it is gone.)
            let client = client.filter(|c| written || c.ready_state() != ReadyState::Closed);
            if let Some(client) = client {
                client.server.gateway.transmitted(&client, written);
            }
        };
        self.then(Box::new(callback), |state| send(state, Written::Told));
    }

    /// Writes a frame marked [`Written::Told`]. `callback` comes in `process.nextTick()` if
    /// the system takes the frame at once, or if the client is not open; else in a turn of
    /// its own.
    fn then(&self, callback: Callback, write: impl FnOnce(&mut State)) {
        let told = {
            let mut state = self.state();
            if state.ready == ReadyState::Open {
                state.callbacks.push_back(callback);
                write(&mut state);
                std::mem::take(&mut state.told)
            } else {
                write(&mut state);
                vec![(callback, false)]
            }
        };
        for (callback, written) in told {
            js::next_tick(move || callback(written));
        }
    }

    /// The callbacks of what the system took later.
    fn tell(self: &Arc<Self>) {
        let _realm = realm::enter();
        let told = std::mem::take(&mut self.state().told);
        for (callback, written) in told {
            callback(written);
        }
        self.state().written_in_turn();
        run_microtasks();
        self.gone();
    }

    /// The adapter's `onMessage()`: what a handler returned, serialized. Reading stops
    /// while too much waits for the client.
    pub fn reply(self: &Arc<Self>, data: Data<'_>) {
        {
            let mut state = self.state();
            if state.ready != ReadyState::Open {
                return;
            }
            state.replies += 1;
            state.send(data, SendOptions::default(), Written::Reply);
        }
        if self.within_limit() {
            self.state().update_paused();
        }
    }

    /// `client.close(code, reason)`
    pub fn close(&self, code: Option<u16>, reason: &[u8]) -> Result<(), CloseError> {
        let mut state = self.state();
        let error = if code.is_some_and(|code| !frames::is_valid_status_code(code)) {
            Some(CloseError::Code)
        } else if code.is_some() && reason.len() > 123 {
            Some(CloseError::Reason)
        } else {
            None
        };
        if let Some(error) = error
            && state.ready == ReadyState::Open
        {
            if !self.server.releases.refused_close_stays_open {
                state.ready = ReadyState::Closing;
            }
            return Err(error);
        }
        state.close(code, reason, &self.server);
        Ok(())
    }

    /// `client.terminate()`
    pub fn terminate(self: &Arc<Self>) {
        self.state().terminate();
        self.gone();
    }

    /// The adapter's `isBacklogged` of a gateway changed: more messages wait than it
    /// handles at the same time.
    pub fn backlogged(self: &Arc<Self>, backlogged: bool) {
        let mut state = self.state();
        if backlogged {
            state.backlogs += 1;
        } else {
            state.backlogs = state.backlogs.saturating_sub(1);
        }
        let paused = state.paused;
        state.update_paused();
        if paused && !state.paused && !state.ahead.is_empty() {
            // `socket.resume()`: what is read already flows in the next tick, in front of
            // the timers that are due.
            state.flowing = true;
            let client = Arc::clone(self);
            js::next_tick(move || client.flow());
        }
    }

    /// Gives what the socket had read while it was paused.
    fn flow(self: &Arc<Self>) {
        let chunks = {
            let mut state = self.state();
            state.flowing = false;
            state.wake();
            // A destroyed socket keeps what it has for its `close` event.
            if state.paused || state.socket.is_none() && !state.broken {
                return;
            }
            std::mem::take(&mut state.ahead)
        };
        if !chunks.is_empty() {
            self.turn(chunks);
        }
    }

    /// A message is handled, and everything its handler returned is sent: the adapter's
    /// `probeSendBuffer()`. What an exception filter sent is no reply, so a ping behind it
    /// tells when it is written.
    pub fn handled(&self) {
        let mut state = self.state();
        if !self.server.releases.probes_send_buffer
            || state.probing
            || state.replies > 0
            || state.ready != ReadyState::Open
            || state.buffered() <= HIGH_WATER_MARK
        {
            return;
        }
        state.probing = true;
        state.write(frames::ping(&[]), None, Written::Probe);
        state.update_paused();
    }

    /// The two filters in front of the adapter's handlers.
    fn takes_messages(self: &Arc<Self>) -> bool {
        self.ready_state() == ReadyState::Open && self.within_limit()
    }

    /// The adapter's `ensureSendBufferWithinLimit()`.
    fn within_limit(self: &Arc<Self>) -> bool {
        let limit = self.server.options.max_send_buffer;
        let buffered = {
            let state = self.state();
            let buffered = state.buffered();
            if limit == 0 || buffered <= limit {
                return true;
            }
            if state.ready != ReadyState::Open {
                return false;
            }
            buffered
        };
        self.server.gateway.report(Some(self), Report::Overflow(format!(
            "Closing a client with {buffered} bytes queued for it, more than \"maxSendBufferSize\" ({limit})"
        )));
        self.state().terminate();
        false
    }

    /// Lets the end of the connection have its turn, if the socket is destroyed.
    fn gone(self: &Arc<Self>) {
        let leaves = {
            let mut state = self.state();
            state.heard();
            let leaves = state.socket.is_none() && !state.leaving;
            state.leaving |= leaves;
            leaves
        };
        if leaves {
            super::closing(Arc::clone(self));
        }
    }

    /// One turn: the chunks the socket gave, each with every frame it makes whole.
    fn turn(self: &Arc<Self>, chunks: impl IntoIterator<Item = Bytes>) {
        let _realm = realm::enter();
        let mut chunks = chunks.into_iter();
        while let Some(chunk) = chunks.next() {
            let (events, error) = {
                let mut state = self.state();
                if state.socket.is_none() && !state.broken {
                    break;
                }
                if state.paused && !state.deaf {
                    // Something in this turn paused the client: Node gives no more.
                    let rest = std::iter::once(chunk).chain(chunks.by_ref());
                    let rest = rest.collect::<Vec<_>>();
                    for chunk in rest.into_iter().rev() {
                        state.ahead.push_front(chunk);
                    }
                    break;
                }
                state.receive(chunk)
            };
            self.batch(events, error);
        }
        self.state().written_in_turn();
        run_microtasks();
        self.gone();
    }

    fn batch(self: &Arc<Self>, events: Vec<Event>, error: Option<ProtocolError>) {
        let mut batch = Batched {
            client: self,
            events: events.into_iter(),
            late: None,
        };
        if !batch.events.as_slice().is_empty() {
            self.server.gateway.messages(self, &mut batch);
            // What the gateway did not take.
            batch.by_ref().for_each(drop);
        }
        // `process.nextTick()`: behind all that ran, in front of its microtasks.
        if let Some(error) = error {
            self.state().fail(error.status, &self.server);
            let heard = self.hears(On::Error, || vec![exception::caught(error.thrown())]);
            self.server
                .gateway
                .report(Some(self), Report::Failed(error));
            if let Some(heard) = heard {
                heard.late(self);
            }
        }
    }

    /// The socket's `close` event, in a turn of its own.
    pub(super) fn closed(self: &Arc<Self>) {
        // What was read and not given yet, in one chunk. No message in it gets anywhere any
        // more, but a close frame has its code.
        let rest = {
            let mut state = self.state();
            if state.ready == ReadyState::Closed {
                return;
            }
            state.ready = ReadyState::Closing;
            let rest = std::mem::take(&mut state.ahead);
            if rest.is_empty() || state.deaf {
                (Vec::new(), None)
            } else {
                let rest = rest.iter().flat_map(|chunk| chunk.iter().copied());
                let rest = rest.collect::<Bytes>();
                state.receive(rest)
            }
        };
        self.batch(rest.0, rest.1);
        let (code, reason, never) = {
            let mut state = self.state();
            state.ready = ReadyState::Closed;
            let reason = std::mem::take(&mut state.close_reason);
            // `errorBuffer()`: what waited to be written when the socket was destroyed.
            let never = std::mem::take(&mut state.callbacks);
            (state.close_code, reason, never)
        };
        for callback in never {
            callback(false);
        }
        let heard = self.hears(On::Close, || {
            let reason = node::buffer(reason.clone());
            vec![Value::Number(f64::from(code)), reason]
        });
        self.server.forget(self);
        self.server.gateway.disconnected(self, code, &reason);
        if let Some(heard) = heard {
            heard.late(self);
        }
        run_microtasks();
    }
}

impl State {
    /// `socket.writableLength + sender._bufferedBytes`
    fn buffered(&self) -> usize {
        self.out.flight.counted + self.out.waiting.counted + self.unsent
    }

    fn wake(&mut self) {
        if let Some(task) = self.task.take() {
            task.wake();
        }
    }

    fn send(&mut self, data: Data<'_>, options: SendOptions, done: Written) {
        let (bytes, length, binary);
        let utf8;
        match data {
            Data::Text(text) => {
                utf8 = text.to_utf8();
                (bytes, length, binary) = (utf8.as_slice(), text.len(), false);
            }
            Data::Binary(data) => (bytes, length, binary) = (data, data.len(), true),
        }
        if self.ready != ReadyState::Open {
            self.unsent += bytes.len();
            return;
        }
        let binary = options.binary.unwrap_or(binary);
        let first = !std::mem::replace(&mut self.in_pieces, !options.fin);
        let frame = frames::piece(bytes, binary, first, options.fin);
        let counted = frame.len() - bytes.len() + length;
        self.write(frame, Some(counted), done);
    }

    fn control(&mut self, control: Control, data: &[u8], done: Written) {
        if self.ready != ReadyState::Open {
            self.unsent += data.len();
            return;
        }
        let frame = match control {
            Control::Ping => frames::ping(data),
            Control::Pong => frames::pong(data),
        };
        self.write(frame, None, done);
    }

    /// `socket.write()`: to the system at once, if nothing is in front of it.
    fn write(&mut self, frame: Vec<u8>, counted: Option<usize>, done: Written) {
        let counted = counted.unwrap_or(frame.len());
        let idle = self.out.flight.frames.is_empty();
        let batch = if idle {
            &mut self.out.flight
        } else {
            &mut self.out.waiting
        };
        batch.frames.push_back(frame);
        batch.counted += counted;
        if done != Written::Nobody {
            batch.done.push(done);
        }
        if done == Written::Pong {
            self.pongs += 1;
        }
        if idle {
            self.flush(true);
            // The task waits for the rest, or finds the socket gone.
            if !self.out.flight.frames.is_empty() || self.socket.is_none() {
                self.wake();
            }
        }
    }

    /// Writes what the system takes. `now`: from the code that writes, not from the task.
    fn flush(&mut self, now: bool) {
        while !self.out.flight.frames.is_empty() {
            let Some(socket) = &self.socket else { return };
            let parts = self.out.flight.frames.iter().take(64).enumerate();
            let parts = parts.map(|(index, frame)| {
                let from = if index == 0 { self.out.taken } else { 0 };
                IoSlice::new(&frame[from..])
            });
            let written = match socket.try_write_vectored(&parts.collect::<Vec<_>>()) {
                Ok(written) => written,
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => return,
                Err(_) => return self.breaks(Side::Writing),
            };
            let mut written = self.out.taken + written;
            while let Some(frame) = self.out.flight.frames.front()
                && written >= frame.len()
            {
                written -= frame.len();
                self.out.flight.frames.pop_front();
            }
            self.out.taken = written;
            if self.out.flight.frames.is_empty() {
                let flight = std::mem::take(&mut self.out.waiting);
                let flown = std::mem::replace(&mut self.out.flight, flight);
                for done in flown.done {
                    self.written(done, now);
                }
            }
        }
    }

    /// The callback of a write.
    fn written(&mut self, done: Written, now: bool) {
        match done {
            Written::Nobody => {}
            Written::Pong if now => self.pongs_taken += 1,
            Written::Pong => self.pongs -= 1,
            Written::Reply => {
                self.replies -= 1;
                self.update_paused();
            }
            Written::Close => {
                self.close_sent = true;
                if self.close_received || self.failed {
                    self.end();
                }
            }
            Written::Probe => {
                self.probing = false;
                self.update_paused();
            }
            Written::Told => {
                let callback = self.callbacks.pop_front();
                self.told.extend(callback.map(|callback| (callback, true)));
            }
        }
    }

    /// The code that ran is done, and ws hears of what the system took at once.
    fn written_in_turn(&mut self) {
        self.pongs -= std::mem::take(&mut self.pongs_taken);
        self.heard();
    }

    /// Reading or writing failed. The callbacks of what was not written run at once, so a
    /// client that was paused for its replies goes on. Where writing failed, the socket's
    /// `error` event comes behind that, and what was read of the client is still handled;
    /// where reading failed, the socket is destroyed first, and gives nothing any more.
    fn breaks(&mut self, side: Side) {
        match side {
            Side::Reading => self.destroy(),
            Side::Writing => self.broken = true,
        }
        self.socket = None;
        self.untold();
        self.replies = 0;
        self.probing = false;
        self.update_paused();
        self.wake();
    }

    /// The socket is gone: a frame that waits is never written.
    fn untold(&mut self) {
        if !self.callbacks.is_empty() {
            let never = std::mem::take(&mut self.callbacks);
            self.told
                .extend(never.into_iter().map(|told| (told, false)));
            self.out = Out::default();
        }
    }

    /// `socketOnError()`
    fn heard(&mut self) {
        if std::mem::take(&mut self.broken) && self.ready == ReadyState::Open {
            self.ready = ReadyState::Closing;
        }
    }

    /// `receiverOnPing()`
    fn pinged(&mut self, data: &[u8], server: &Server) {
        let limited = server.releases.pong_limit;
        if self.ready != ReadyState::Open {
            if !limited {
                self.unsent += data.len();
            }
        } else if limited && self.pongs >= MAX_PENDING_PONGS {
            self.terminate();
        } else {
            self.write(frames::pong(data), None, Written::Pong);
        }
    }

    /// `receiverOnConclude()`
    fn concluded(&mut self, code: u16, reason: Vec<u8>, server: &Server) {
        self.close_received = true;
        self.close_code = code;
        self.close(Some(code).filter(|&code| code != 1005), &reason, server);
        self.close_reason = reason;
    }

    /// `receiverOnError()`
    fn fail(&mut self, status: u16, server: &Server) {
        self.failed = true;
        self.close(Some(status), &[], server);
    }

    fn close(&mut self, code: Option<u16>, reason: &[u8], server: &Server) {
        match self.ready {
            ReadyState::Closed => {}
            ReadyState::Closing => {
                if self.close_sent && (self.close_received || self.failed) {
                    self.end();
                }
            }
            ReadyState::Open => {
                self.ready = ReadyState::Closing;
                self.close_timer = Some(Instant::now() + server.options.close_timeout);
                self.write(frames::close(code, reason), None, Written::Close);
                self.wake();
            }
        }
    }

    /// `socket.end()`
    fn end(&mut self) {
        self.ends = true;
        self.wake();
    }

    fn terminate(&mut self) {
        if self.ready != ReadyState::Closed {
            self.destroy();
        }
    }

    /// `socket.destroy()`: the descriptor is closed now, what was not written is dropped.
    fn destroy(&mut self) {
        if self.ready == ReadyState::Open {
            self.ready = ReadyState::Closing;
        }
        self.socket = None;
        self.wake();
    }

    fn receive(&mut self, chunk: Bytes) -> (Vec<Event>, Option<ProtocolError>) {
        if self.deaf {
            return (Vec::new(), None);
        }
        let (events, error) = self.receiver.write(chunk);
        self.deaf = error.is_some() || matches!(events.last(), Some(Event::Close(..)));
        (events, error)
    }

    /// The adapter's `updatePaused()`.
    fn update_paused(&mut self) {
        let waits = self.replies > 0 || self.probing;
        let pauses = self.backlogs > 0 || waits && self.buffered() > HIGH_WATER_MARK;
        if pauses != self.paused {
            self.paused = pauses;
            self.ping_timer = pauses.then(|| Instant::now() + PAUSED_PING);
            self.wake();
        }
    }

    fn timer(&self) -> Option<Instant> {
        self.close_timer.into_iter().chain(self.ping_timer).min()
    }

    /// The time of [`State::timer`] came.
    fn timed_out(&mut self) {
        let now = Instant::now();
        if self.close_timer.is_some_and(|at| at <= now) {
            return self.destroy();
        }
        if self.ping_timer.is_some_and(|at| at <= now) {
            // The adapter's `pingPausedClient()`: a write tells whether the client is
            // still there.
            self.ping_timer = (self.ready == ReadyState::Open).then(|| now + PAUSED_PING);
            if self.ready == ReadyState::Open && self.buffered() == 0 {
                self.write(frames::ping(&[]), None, Written::Nobody);
            }
        }
    }

    /// Writes what waits, then the end.
    fn poll_write(&mut self, cx: &mut Context<'_>) {
        while !self.out.flight.frames.is_empty() {
            let Some(socket) = &self.socket else { break };
            match socket.poll_write_ready(cx) {
                Poll::Pending => break,
                Poll::Ready(Err(_)) => self.breaks(Side::Writing),
                Poll::Ready(Ok(())) => self.flush(false),
            }
        }
        if !self.told.is_empty() {
            return;
        }
        if self.ends && !self.end_sent && self.out.flight.frames.is_empty() {
            self.end_sent = true;
            if let Some(socket) = &mut self.socket
                && !matches!(Pin::new(socket).poll_shutdown(cx), Poll::Ready(Ok(())))
            {
                self.destroy();
            }
        }
    }

    /// A paused socket gives nothing. After the last frame it goes on, for its end.
    fn gives(&self) -> bool {
        !self.paused && !self.flowing || self.deaf
    }

    /// Goes on with the socket; `timer` is the one the task waits for.
    fn poll(&mut self, timer: Option<Instant>, cx: &mut Context<'_>) -> Poll<Woken> {
        self.task = Some(cx.waker().clone());
        if !self.told.is_empty() {
            return Poll::Ready(Woken::Told);
        }
        if self.out.flight.frames.is_empty() {
            self.sides = None;
        } else if !matches!(&self.sides, Some(sides) if sides.task.will_wake(cx.waker())) {
            self.sides = Some(Sides::new(cx.waker()));
        }
        let (reading, writing) = match &self.sides {
            Some(sides) => {
                let first = sides.first.swap(0, Ordering::AcqRel);
                self.reads_first |= first == Side::Reading as u8;
                (sides.reading.clone(), sides.writing.clone())
            }
            None => (cx.waker().clone(), cx.waker().clone()),
        };
        let mut reading = Context::from_waker(&reading);
        let mut writing = Context::from_waker(&writing);
        if !self.reads_first {
            self.poll_write(&mut writing);
        }
        if !self.told.is_empty() {
            return Poll::Ready(Woken::Told);
        }
        loop {
            if self.socket.is_some() && self.gives() && !self.ahead.is_empty() {
                return Poll::Ready(Woken::Read(self.ahead.drain(..).collect()));
            }
            let ahead = self.ahead.iter().map(Bytes::len).sum::<usize>();
            let read = match &mut self.socket {
                Some(socket) if !self.ended && ahead < AHEAD => read(socket, &mut reading),
                _ => Poll::Pending,
            };
            match &read {
                Poll::Pending => {}
                Poll::Ready(Ok(chunk)) if chunk.is_empty() => self.ended = true,
                Poll::Ready(Ok(_)) if self.deaf => {}
                Poll::Ready(Ok(chunk)) => self.ahead.push_back(chunk.clone()),
                Poll::Ready(Err(_)) => self.breaks(Side::Reading),
            }
            if std::mem::take(&mut self.reads_first) {
                self.poll_write(&mut writing);
            } else if read.is_pending() {
                break;
            }
        }
        if !self.told.is_empty() {
            return Poll::Ready(Woken::Told);
        }
        // Node ends a stream that has nothing left to give, paused or not.
        let gives = self.gives();
        if self.ended && (gives || self.ahead.is_empty()) {
            if !self.ends {
                return Poll::Ready(Woken::Ended);
            }
            if self.end_sent {
                self.destroy();
            }
        }
        if self.socket.is_none() {
            let gives = self.broken && !self.paused && !self.flowing && !self.ahead.is_empty();
            return Poll::Ready(if gives {
                Woken::Read(self.ahead.drain(..).collect())
            } else {
                Woken::Gone
            });
        }
        if self.timer() != timer {
            return Poll::Ready(Woken::Timer);
        }
        Poll::Pending
    }
}

/// One read, into a buffer of the thread's: most chunks are short, and a client that waits
/// holds no memory for the next one. Behind a short one it waits for the system to report
/// more, as libuv does.
fn read(socket: &mut TcpStream, cx: &mut Context<'_>) -> Poll<io::Result<Bytes>> {
    thread_local! {
        static BUFFER: std::cell::RefCell<Vec<u8>> = std::cell::RefCell::new(vec![0; CHUNK]);
    }
    BUFFER.with_borrow_mut(|buffer| {
        let mut buffer = ReadBuf::new(buffer);
        ready!(Pin::new(socket).poll_read(cx, &mut buffer))?;
        Poll::Ready(Ok(Bytes::copy_from_slice(buffer.filled())))
    })
}

/// Goes on with a client's socket until it is gone; `body` is that of its request.
pub(super) async fn run(client: Arc<Client>, mut body: UpgradeBody) {
    loop {
        let timer = client.state().timer();
        let woken = poll_fn(|cx| client.state().poll(timer, cx));
        let woken = match timer {
            None => woken.await,
            Some(at) => tokio::select! {
                woken = woken => woken,
                () = tokio::time::sleep_until(at) => {
                    client.state().timed_out();
                    continue;
                }
            },
        };
        match woken {
            Woken::Timer => {}
            Woken::Told => client.tell(),
            Woken::Read(chunks) => {
                let chunks = chunks
                    .into_iter()
                    .map(|chunk| body.skip(chunk))
                    .filter(|chunk| !chunk.is_empty())
                    .collect::<Vec<_>>();
                if !chunks.is_empty() {
                    client.turn(chunks);
                }
            }
            // `socketOnEnd()`
            Woken::Ended => {
                let mut state = client.state();
                state.ready = ReadyState::Closing;
                state.deaf = true;
                state.end();
            }
            Woken::Gone => return client.gone(),
        }
    }
}
