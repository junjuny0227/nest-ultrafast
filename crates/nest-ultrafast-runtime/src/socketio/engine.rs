//! engine.io 6.6.13: sessions (`Socket`), the checks of a request (`Server`), heartbeats,
//! and the upgrade from polling to WebSocket. Protocol 4 only: `allowEIO3` is refused by
//! the build.
//!
//! JavaScript's listeners are calls here. A transport has one [`Owner`], who hears of its
//! packets and its end: nobody, a session, or a [`Probe`] while a session tries it out.

use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex, MutexGuard, OnceLock, PoisonError, Weak,
        atomic::{AtomicBool, AtomicU32, Ordering},
    },
};

use base64::{Engine as _, engine::general_purpose::URL_SAFE};

use super::{
    client::Client,
    options::{Options, TransportName},
    packet::{self, Data, Kind, Packet},
    polling::{Polling, Step},
    timers::{self, Timer},
};
use crate::{
    express::RequestHead,
    js::{JsString, Object, Value, number},
    ws,
};

pub(super) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// `Server.errors`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Refusal {
    UnknownTransport = 0,
    UnknownSid = 1,
    BadHandshakeMethod = 2,
    BadRequest = 3,
    UnsupportedProtocolVersion = 5,
}

impl Refusal {
    pub(super) fn message(self) -> &'static str {
        match self {
            Refusal::UnknownTransport => "Transport unknown",
            Refusal::UnknownSid => "Session ID unknown",
            Refusal::BadHandshakeMethod => "Bad handshake method",
            Refusal::BadRequest => "Bad request",
            Refusal::UnsupportedProtocolVersion => "Unsupported protocol version",
        }
    }
}

/// A request, with its query as engine.io reads it.
pub(super) struct Request {
    pub(super) head: RequestHead,
    query: Vec<(String, String)>,
}

impl Request {
    pub(super) fn new(head: RequestHead) -> Arc<Request> {
        // A target that starts with the server's path is always a URL's.
        let base = url::Url::parse("https://socket.io").expect("it is a URL");
        let query = base.join(&head.original_url).map_or_else(
            |_| Vec::new(),
            |url| {
                let pairs = url.query_pairs();
                pairs
                    .map(|(key, value)| (key.into(), value.into()))
                    .collect()
            },
        );
        Arc::new(Request { head, query })
    }

    /// `req._query[name]`: of several the last.
    pub(super) fn query(&self, name: &str) -> Option<&str> {
        let mut pairs = self.query.iter().rev();
        pairs
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    pub(super) fn sid(&self) -> Option<&str> {
        self.query("sid").filter(|sid| !sid.is_empty())
    }

    pub(super) fn query_object(&self) -> Value {
        let mut object = Object::new();
        for (key, value) in &self.query {
            object.set(JsString::from(key.as_str()), Value::str(value));
        }
        Value::from_object(object)
    }

    fn header(&self, name: &str) -> Option<String> {
        self.head.header(name).map(|value| value.to_string_lossy())
    }

    pub(super) fn header_or_empty(&self, name: &str) -> String {
        self.header(name).unwrap_or_default()
    }
}

/// `base64id.generateId()`: 20 characters of the URL's alphabet.
pub(super) fn generate_id() -> String {
    static SEQUENCE: AtomicU32 = AtomicU32::new(0);
    let mut bytes = [0; 15];
    random(&mut bytes[..12]);
    let sequence = SEQUENCE.fetch_add(1, Ordering::Relaxed).to_be_bytes();
    // `writeInt32BE(sequence, 11)`, and the random bytes over its first.
    bytes[12..].copy_from_slice(&sequence[1..]);
    URL_SAFE.encode(bytes)
}

/// Random bytes, read ahead as Node does: a system call per client would cost more than the
/// rest of its handshake.
fn random(into: &mut [u8]) {
    static AHEAD: Mutex<Vec<u8>> = Mutex::new(Vec::new());
    let mut ahead = lock(&AHEAD);
    if ahead.len() < into.len() {
        ahead.resize(4096, 0);
        crate::js::crypto::fill_random(&mut ahead).expect("the system has random bytes");
    }
    let rest = ahead.len() - into.len();
    into.copy_from_slice(&ahead[rest..]);
    ahead.truncate(rest);
}

/// `readyState` of a session and of a transport.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Ready {
    Open,
    Closing,
    Closed,
}

/// `Server` of engine.io.
pub(super) struct Engine {
    pub(super) options: Options,
    /// The server of Socket.IO on top.
    pub(super) server: OnceLock<Weak<super::Server>>,
    sessions: Mutex<Sessions>,
    closed: AtomicBool,
}

#[derive(Default)]
struct Sessions {
    by_id: HashMap<String, (u64, Arc<Session>)>,
    count: u64,
}

impl Engine {
    pub(super) fn new(options: Options) -> Arc<Engine> {
        Arc::new(Engine {
            options,
            server: OnceLock::new(),
            sessions: Mutex::default(),
            closed: AtomicBool::new(false),
        })
    }

    pub(super) fn session(&self, id: &str) -> Option<Arc<Session>> {
        let sessions = lock(&self.sessions);
        sessions
            .by_id
            .get(id)
            .map(|(_, session)| Arc::clone(session))
    }

    /// `verify()`
    pub(super) fn verify(&self, request: &Request, upgrade: bool) -> Result<(), Refusal> {
        let transport = request.query("transport");
        let known = self.options.transports.iter();
        let transport =
            transport.and_then(|name| known.copied().find(|known| known.name() == name));
        let Some(transport) = transport else {
            return Err(Refusal::UnknownTransport);
        };
        // (No `Origin` that Node's parser lets through has a character that is refused.)
        if let Some(sid) = request.sid() {
            let Some(session) = self.session(sid) else {
                return Err(Refusal::UnknownSid);
            };
            // Every session speaks protocol 4.
            if !upgrade && session.transport().name() != transport
                || request.query("EIO") != Some("4")
            {
                return Err(Refusal::BadRequest);
            }
            return Ok(());
        }
        if request.head.method != "GET" {
            return Err(Refusal::BadHandshakeMethod);
        }
        if transport == TransportName::WebSocket && !upgrade {
            return Err(Refusal::BadRequest);
        }
        Ok(())
    }

    /// `handshake()`, once the protocol is known to be the right one: a new session over
    /// `transport`. What becomes of the request, if it is one that polls; `headers` are
    /// those of its answer so far.
    pub(super) fn handshake(
        self: &Arc<Self>,
        transport: Transport,
        request: &Arc<Request>,
        headers: Vec<(String, String)>,
    ) -> Option<Step> {
        let session = Session::open(self, transport.clone(), request);
        let step = match &transport {
            Transport::Polling(polling) => {
                polling.cookie_for(&session.id);
                let step = polling.request(request, headers);
                polling.answer_waiting();
                Some(step)
            }
            Transport::WebSocket(_) => None,
        };
        {
            let mut sessions = lock(&self.sessions);
            sessions.count += 1;
            let entry = (sessions.count, Arc::clone(&session));
            sessions.by_id.insert(session.id.clone(), entry);
        }
        if let Some(server) = self.server.get().and_then(Weak::upgrade) {
            let client = Client::new(&server, &session);
            lock(&session.state).client = Some(client);
        }
        step
    }

    pub(super) fn count(&self) -> usize {
        lock(&self.sessions).by_id.len()
    }

    fn forget(&self, id: &str) {
        lock(&self.sessions).by_id.remove(id);
    }

    /// Every session, in the order they came.
    fn all(&self) -> Vec<Arc<Session>> {
        let mut sessions = {
            let sessions = lock(&self.sessions);
            sessions.by_id.values().cloned().collect::<Vec<_>>()
        };
        sessions.sort_by_key(|(number, _)| *number);
        sessions.into_iter().map(|(_, session)| session).collect()
    }

    /// `close()`: no WebSocket gets in any more, and every session ends.
    pub(super) fn close(&self) {
        self.closed.store(true, Ordering::SeqCst);
        for session in self.all() {
            session.close(true);
        }
    }

    pub(super) fn is_closed(&self) -> bool {
        self.closed.load(Ordering::SeqCst)
    }

    /// `forceCloseConnections`: the HTTP server destroys every connection, and its `close`
    /// event ends the sessions before the connections have theirs.
    pub(super) fn cut(&self) {
        for session in self.all() {
            match session.transport() {
                Transport::Polling(polling) => polling.cut(),
                Transport::WebSocket(socket) => {
                    if let Some(client) = socket.client() {
                        client.terminate();
                    }
                }
            }
        }
        self.close();
    }
}

/// `Socket` of engine.io: a client, whatever transport it uses.
pub(super) struct Session {
    pub(super) id: String,
    engine: Arc<Engine>,
    pub(super) request: Arc<Request>,
    /// `request.headers` and `request._query`, once somebody wants them: the same objects
    /// for the sockets of every namespace.
    objects: OnceLock<(Value, Value)>,
    /// This session and its request as the application has them.
    values: (OnceLock<Value>, OnceLock<Value>),
    /// The message of the error behind a "transport error".
    error: OnceLock<String>,
    state: Mutex<State>,
}

struct State {
    ready: Ready,
    transport: Transport,
    /// The transport that is being tried out, and whether one ever took over.
    probe: Option<Arc<Probe>>,
    upgraded: bool,
    /// `writeBuffer`
    waiting: Vec<Packet>,
    ping_timeout: Option<Timer>,
    refreshed: bool,
    ping_interval: Option<Timer>,
    /// `once('drain')` of `close()`, and its `discard`.
    closes: Option<bool>,
    client: Option<Arc<Client>>,
}

impl Session {
    /// The constructor, `onOpen()` included.
    fn open(engine: &Arc<Engine>, transport: Transport, request: &Arc<Request>) -> Arc<Session> {
        let session = Arc::new(Session {
            id: generate_id(),
            engine: Arc::clone(engine),
            request: Arc::clone(request),
            objects: OnceLock::new(),
            values: Default::default(),
            error: OnceLock::new(),
            state: Mutex::new(State {
                ready: Ready::Open,
                transport: transport.clone(),
                probe: None,
                upgraded: false,
                waiting: Vec::new(),
                ping_timeout: None,
                refreshed: false,
                ping_interval: None,
                closes: None,
                client: None,
            }),
        });
        transport.set_owner(Owner::Session(Arc::clone(&session)));
        let options = &engine.options;
        let upgrades = options.allow_upgrades
            && transport.name() == TransportName::Polling
            && options.transports.contains(&TransportName::WebSocket);
        let open = format!(
            r#"{{"sid":"{}","upgrades":[{}],"pingInterval":{},"pingTimeout":{},"maxPayload":{}}}"#,
            session.id,
            if upgrades { r#""websocket""# } else { "" },
            number::to_string(options.ping_interval),
            number::to_string(options.ping_timeout),
            number::to_string(options.max_http_buffer_size),
        );
        session.send(Packet {
            compress: true,
            ..Packet::text(Kind::Open, &open)
        });
        session.schedule_ping();
        session
    }

    pub(super) fn ready(&self) -> Ready {
        lock(&self.state).ready
    }

    pub(super) fn transport(&self) -> Transport {
        lock(&self.state).transport.clone()
    }

    pub(super) fn headers(&self) -> Value {
        self.objects().0.clone()
    }

    pub(super) fn query(&self) -> Value {
        self.objects().1.clone()
    }

    fn objects(&self) -> &(Value, Value) {
        self.objects.get_or_init(|| {
            let head = self.request.head.clone();
            let request = crate::Request::new(head, Vec::new(), Value::Undefined);
            (request.headers(), self.request.query_object())
        })
    }

    pub(super) fn value(&self, make: impl FnOnce() -> Value) -> Value {
        self.values.0.get_or_init(make).clone()
    }

    pub(super) fn request_value(&self, make: impl FnOnce() -> Value) -> Value {
        self.values.1.get_or_init(make).clone()
    }

    /// The client of Socket.IO listens no more.
    pub(super) fn leave(&self) {
        let client = lock(&self.state).client.take();
        drop(client);
    }

    fn client(&self) -> Option<Arc<Client>> {
        lock(&self.state).client.clone()
    }

    fn on_packet(self: &Arc<Self>, packet: Packet) {
        let refreshes = {
            let mut state = lock(&self.state);
            if state.ready != Ready::Open {
                return;
            }
            let waits = state.ping_timeout.is_some() && !state.refreshed;
            let refreshes = waits && packet.kind != Kind::Pong;
            state.refreshed |= refreshes;
            refreshes
        };
        if refreshes {
            self.reset_ping_timeout();
        }
        match packet.kind {
            // A client of protocol 4 answers pings, it sends none.
            Kind::Ping => self.on_error("invalid heartbeat direction"),
            Kind::Pong => {
                let timer = lock(&self.state).ping_timeout.take();
                timers::clear(timer);
                self.schedule_ping();
            }
            Kind::Error => self.on_close("parse error"),
            Kind::Message => {
                if let Some(client) = self.client() {
                    client.on_data(packet.data);
                }
            }
            Kind::Open | Kind::Close | Kind::Upgrade | Kind::Noop => {}
        }
    }

    /// `schedulePing()`, and `pingIntervalTimer.refresh()`.
    fn schedule_ping(self: &Arc<Self>) {
        let session = Arc::downgrade(self);
        let timer = timers::set(self.engine.options.ping_interval, move || {
            let Some(session) = session.upgrade() else {
                return;
            };
            lock(&session.state).refreshed = false;
            session.send(Packet {
                compress: true,
                ..Packet::new(Kind::Ping)
            });
            session.reset_ping_timeout();
        });
        let before = lock(&self.state).ping_interval.replace(timer);
        timers::clear(before);
    }

    fn reset_ping_timeout(self: &Arc<Self>) {
        let session = Arc::downgrade(self);
        let timer = timers::set(self.engine.options.ping_timeout, move || {
            if let Some(session) = session.upgrade() {
                session.on_close("ping timeout");
            }
        });
        let before = lock(&self.state).ping_timeout.replace(timer);
        timers::clear(before);
    }

    /// `_maybeUpgrade()`
    pub(super) fn maybe_upgrade(self: &Arc<Self>, transport: Transport) {
        let probe = Arc::new(Probe {
            session: Arc::clone(self),
            transport: transport.clone(),
            timers: Mutex::default(),
        });
        lock(&self.state).probe = Some(Arc::clone(&probe));
        let timed = Arc::clone(&probe);
        let timeout = timers::set(self.engine.options.upgrade_timeout, move || {
            timed.cleanup();
            timed.transport.close(After::Nothing);
        });
        lock(&probe.timers).0 = Some(timeout);
        transport.set_owner(Owner::Probe(probe));
    }

    /// Whether another transport is being tried out, or took over.
    pub(super) fn upgrades(&self) -> bool {
        let state = lock(&self.state);
        state.probe.is_some() || state.upgraded
    }

    fn clear_transport(&self) {
        let transport = self.transport();
        transport.set_owner(Owner::Nobody);
        transport.close(After::Nothing);
        let timer = lock(&self.state).ping_timeout.take();
        timers::clear(timer);
    }

    /// `onError()`
    fn on_error(&self, message: impl Into<String>) {
        let _ = self.error.set(message.into());
        self.on_close("transport error");
    }

    /// The message of the error that ended it, if one did.
    pub(super) fn error(&self) -> Option<&str> {
        self.error.get().map(String::as_str)
    }

    /// `onClose()`: the end, whoever caused it.
    pub(super) fn on_close(&self, reason: &'static str) {
        let timers = {
            let mut state = lock(&self.state);
            if state.ready == Ready::Closed {
                return;
            }
            state.ready = Ready::Closed;
            state.waiting.clear();
            state.closes = None;
            [state.ping_interval.take(), state.ping_timeout.take()]
        };
        timers.into_iter().for_each(timers::clear);
        self.clear_transport();
        self.engine.forget(&self.id);
        if let Some(client) = self.client() {
            client.on_close(reason);
        }
        let probe = lock(&self.state).probe.clone();
        if let Some(probe) = probe {
            probe.fail();
        }
    }

    /// `sendPacket()`
    pub(super) fn send(self: &Arc<Self>, packet: Packet) {
        {
            let mut state = lock(&self.state);
            if state.ready != Ready::Open {
                return;
            }
            state.waiting.push(packet);
        }
        self.flush();
    }

    /// `write()` of a message.
    pub(super) fn write(self: &Arc<Self>, data: Data, compress: bool) {
        self.send(Packet {
            data: Some(data),
            compress,
            ..Packet::new(Kind::Message)
        });
    }

    fn flush(self: &Arc<Self>) {
        let transport = self.transport();
        if !transport.is_writable() {
            return;
        }
        let packets = {
            let mut state = lock(&self.state);
            if state.ready == Ready::Closed || state.waiting.is_empty() {
                return;
            }
            std::mem::take(&mut state.waiting)
        };
        transport.send(packets);
        let closes = lock(&self.state).closes.take();
        if let Some(discard) = closes {
            self.close_transport(discard);
        }
    }

    /// `close()`: what waits is sent first, unless `discard`.
    pub(super) fn close(self: &Arc<Self>, discard: bool) {
        {
            let mut state = lock(&self.state);
            let discards = discard && state.ready != Ready::Closed;
            if !discards {
                if state.ready != Ready::Open {
                    return;
                }
                state.ready = Ready::Closing;
                if !state.waiting.is_empty() {
                    state.closes = Some(discard);
                    return;
                }
            }
        }
        self.close_transport(discard);
    }

    fn close_transport(self: &Arc<Self>, discard: bool) {
        let transport = self.transport();
        if discard {
            transport.discard();
        }
        transport.close(After::ForcedClose(Arc::clone(self)));
    }
}

/// A transport a session tries out (`_maybeUpgrade()`), until the client says it works.
pub(super) struct Probe {
    session: Arc<Session>,
    transport: Transport,
    /// `upgradeTimeoutTimer` and `checkIntervalTimer`
    timers: Mutex<(Option<Timer>, Option<Timer>)>,
}

impl Probe {
    fn on_packet(self: &Arc<Self>, packet: Packet) {
        let session = &self.session;
        if packet.kind == Kind::Ping && packet.is_text("probe") {
            self.transport.send(vec![Packet::text(Kind::Pong, "probe")]);
            self.check_later();
        } else if packet.kind == Kind::Upgrade && session.ready() != Ready::Closed {
            self.cleanup();
            session.transport().discard();
            lock(&session.state).upgraded = true;
            session.clear_transport();
            lock(&session.state).transport = self.transport.clone();
            self.transport
                .set_owner(Owner::Session(Arc::clone(session)));
            session.flush();
            if session.ready() == Ready::Closing {
                self.transport
                    .close(After::ForcedClose(Arc::clone(session)));
            }
        } else {
            self.cleanup();
            self.transport.close(After::Nothing);
        }
    }

    /// `setInterval(check, 100)`: a request that waits is answered, so that the client can
    /// stop polling.
    fn check_later(self: &Arc<Self>) {
        let probe = Arc::downgrade(self);
        let timer = timers::set(100.0, move || {
            let Some(probe) = probe.upgrade() else { return };
            let transport = probe.session.transport();
            if transport.name() == TransportName::Polling && transport.is_writable() {
                transport.send(vec![Packet::new(Kind::Noop)]);
            }
            probe.check_later();
        });
        let before = lock(&self.timers).1.replace(timer);
        timers::clear(before);
    }

    fn cleanup(&self) {
        let (timeout, check) = std::mem::take(&mut *lock(&self.timers));
        timers::clear(timeout);
        timers::clear(check);
        self.transport.set_owner(Owner::Nobody);
        let probe = lock(&self.session.state).probe.take();
        drop(probe);
    }

    /// The transport broke or closed, or the session did.
    fn fail(&self) {
        self.cleanup();
        self.transport.close(After::Nothing);
    }
}

/// Who listens to a transport.
#[derive(Clone)]
pub(super) enum Owner {
    Nobody,
    Session(Arc<Session>),
    Probe(Arc<Probe>),
}

impl Owner {
    pub(super) fn packet(&self, packet: Packet) {
        match self {
            Owner::Nobody => {}
            Owner::Session(session) => session.on_packet(packet),
            Owner::Probe(probe) => probe.on_packet(packet),
        }
    }

    pub(super) fn ready(&self) {
        if let Owner::Session(session) = self {
            session.flush();
        }
    }

    pub(super) fn error(&self, message: impl Into<String>) {
        match self {
            Owner::Nobody => {}
            Owner::Session(session) => session.on_error(message),
            Owner::Probe(probe) => probe.fail(),
        }
    }

    pub(super) fn closed(&self) {
        match self {
            Owner::Nobody => {}
            Owner::Session(session) => session.on_close("transport close"),
            Owner::Probe(probe) => probe.fail(),
        }
    }
}

/// What `transport.close(callback)` calls.
pub(super) enum After {
    Nothing,
    ForcedClose(Arc<Session>),
}

impl After {
    pub(super) fn run(self) {
        if let After::ForcedClose(session) = self {
            session.on_close("forced close");
        }
    }
}

#[derive(Clone)]
pub(super) enum Transport {
    Polling(Arc<Polling>),
    WebSocket(Arc<WebSocket>),
}

impl Transport {
    pub(super) fn name(&self) -> TransportName {
        match self {
            Transport::Polling(_) => TransportName::Polling,
            Transport::WebSocket(_) => TransportName::WebSocket,
        }
    }

    pub(super) fn is_writable(&self) -> bool {
        match self {
            Transport::Polling(polling) => polling.is_writable(),
            Transport::WebSocket(socket) => lock(&socket.state).writable,
        }
    }

    fn set_owner(&self, owner: Owner) {
        // Dropped without the lock: it may be the last of a session.
        let before = match self {
            Transport::Polling(polling) => polling.set_owner(owner),
            Transport::WebSocket(socket) => {
                std::mem::replace(&mut lock(&socket.state).owner, owner)
            }
        };
        drop(before);
    }

    fn send(&self, packets: Vec<Packet>) {
        match self {
            Transport::Polling(polling) => polling.send(packets),
            Transport::WebSocket(socket) => socket.send(&packets),
        }
    }

    fn discard(&self) {
        // Only polling looks at it.
        if let Transport::Polling(polling) = self {
            polling.discard();
        }
    }

    fn close(&self, after: After) {
        match self {
            Transport::Polling(polling) => polling.close(after),
            Transport::WebSocket(socket) => socket.close(after),
        }
    }
}

/// The transport over a connection of [`crate::ws`].
pub(super) struct WebSocket {
    /// Not with `b64` in the client's query.
    binary: bool,
    state: Mutex<WebSocketState>,
}

struct WebSocketState {
    client: Option<Weak<ws::Client>>,
    /// What happens once the client got its answer.
    starts: Option<Box<dyn FnOnce(Arc<WebSocket>) + Send>>,
    ready: Ready,
    writable: bool,
    owner: Owner,
}

impl WebSocket {
    pub(super) fn new(
        request: &Request,
        starts: impl FnOnce(Arc<WebSocket>) + Send + 'static,
    ) -> Arc<WebSocket> {
        Arc::new(WebSocket {
            binary: request.query("b64").is_none_or(str::is_empty),
            state: Mutex::new(WebSocketState {
                client: None,
                starts: Some(Box::new(starts)),
                ready: Ready::Open,
                writable: true,
                owner: Owner::Nobody,
            }),
        })
    }

    fn client(&self) -> Option<Arc<ws::Client>> {
        lock(&self.state).client.as_ref()?.upgrade()
    }

    fn owner(&self) -> Owner {
        lock(&self.state).owner.clone()
    }

    fn send(&self, packets: &[Packet]) {
        lock(&self.state).writable = false;
        let Some(client) = self.client() else { return };
        for (index, packet) in packets.iter().enumerate() {
            let last = index + 1 == packets.len();
            client.transmit(packet::frame(packet, self.binary), last);
        }
    }

    pub(super) fn close(&self, after: After) {
        {
            let mut state = lock(&self.state);
            if state.ready != Ready::Open {
                return;
            }
            state.ready = Ready::Closing;
        }
        if let Some(client) = self.client() {
            let _ = client.close(None, &[]);
        }
        after.run();
    }
}

/// What `ws` tells the transport.
pub(super) struct Listener(pub(super) Arc<WebSocket>);

impl ws::Gateway for Listener {
    fn connected(&self, client: &Arc<ws::Client>, _: &RequestHead) {
        let starts = {
            let mut state = lock(&self.0.state);
            state.client = Some(Arc::downgrade(client));
            state.starts.take()
        };
        if let Some(starts) = starts {
            starts(Arc::clone(&self.0));
        }
    }

    fn messages(&self, _: &Arc<ws::Client>, messages: &mut ws::Batched<'_>) {
        for message in messages {
            let packet = if message.binary {
                Packet {
                    data: Some(Data::Binary(message.data.into())),
                    ..Packet::new(Kind::Message)
                }
            } else {
                packet::decode(JsString::from_utf8_lossy(&message.data).units())
            };
            self.0.owner().packet(packet);
        }
    }

    fn disconnected(&self, _: &Arc<ws::Client>, _: u16, _: &[u8]) {
        lock(&self.0.state).ready = Ready::Closed;
        self.0.owner().closed();
    }

    fn report(&self, _: Option<&Arc<ws::Client>>, report: ws::Report) {
        if let ws::Report::Failed(error) = report {
            let message = format!("{}: {}", error.name, error.message);
            self.0.owner().error(message);
        }
    }

    fn transmitted(&self, _: &Arc<ws::Client>, written: bool) {
        if !written {
            return self.0.owner().error("write error");
        }
        lock(&self.0.state).writable = true;
        self.0.owner().ready();
    }
}
