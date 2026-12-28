//! `Socket` of socket.io: a client in a namespace.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, Weak},
};

use super::{
    client::{Client, Flags},
    engine::{Ready, Session, generate_id, lock},
    namespace::{Broadcast, Namespace, Room, event_data, timed_out},
    parser::{Kind, Packet},
    timers::{self, Timer},
};
use crate::{
    Thrown, Value,
    js::{JsString, Object, date, node::opaque_value, promise::next_tick},
};

/// What a client answered to an `emit()`, or that it did not in time.
pub type AckCallback = Box<dyn FnOnce(Result<Vec<Value>, Thrown>) + Send>;

/// An event of a client.
pub struct Event {
    /// A number is its text, as for an `EventEmitter`.
    pub name: JsString,
    pub args: Vec<Value>,
    /// The function behind the arguments, if the client wants an answer.
    pub ack: Option<Ack>,
}

impl Event {
    /// What `IoAdapter` gives a handler as its data: the argument, or an array of several.
    pub fn data(&self) -> Value {
        match self.args.as_slice() {
            [] => Value::Undefined,
            [data] => data.clone(),
            args => Value::array(args.to_vec()),
        }
    }

    /// `hasRepeatedBinary()` of `IoAdapter`: whether the message refers to the same bytes
    /// twice, which no client of Socket.IO sends.
    pub fn repeats_binary(&self) -> bool {
        let mut waiting = self.args.clone();
        let mut seen = std::collections::HashSet::new();
        while let Some(value) = waiting.pop() {
            let Some(address) = value.address() else {
                continue;
            };
            let binary = crate::js::node::bytes_of(&value).is_some();
            if !seen.insert(address) {
                if binary {
                    return true;
                }
                continue;
            }
            match &value {
                Value::Array(items) => waiting.extend(items.borrow().iter().cloned()),
                Value::Object(object) if !binary => {
                    waiting.extend(object.borrow().entries().map(|(_, item)| item.clone()));
                }
                _ => {}
            }
        }
        false
    }
}

/// The function that acknowledges a packet. The first call counts.
#[derive(Clone)]
pub struct Ack(Arc<Acknowledged>);

struct Acknowledged {
    socket: Arc<Socket>,
    id: f64,
    sent: Mutex<bool>,
}

impl Ack {
    pub fn call(&self, args: Vec<Value>) -> Result<(), Thrown> {
        let _turn = super::enter();
        if *lock(&self.0.sent) {
            return Ok(());
        }
        let data = Some(Value::array(args));
        let socket = &self.0.socket;
        socket.packet(Kind::Ack, Some(self.0.id), data, Flags::default())?;
        *lock(&self.0.sent) = true;
        Ok(())
    }
}

/// `socket.conn`: the session of engine.io, which does not live longer for it.
pub struct Connection(Weak<Session>);

impl Connection {
    /// `transport.name`, or `None` once the session is gone.
    pub fn transport(&self) -> Option<&'static str> {
        Some(self.0.upgrade()?.transport().name().name())
    }

    /// `readyState`
    pub fn ready(&self) -> &'static str {
        match self.0.upgrade().map(|session| session.ready()) {
            Some(Ready::Open) => "open",
            Some(Ready::Closing) => "closing",
            Some(Ready::Closed) | None => "closed",
        }
    }
}

pub struct Socket {
    pub(super) id: String,
    pub(super) namespace: Arc<Namespace>,
    pub(super) client: Arc<Client>,
    handshake: Value,
    data: Mutex<Value>,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    connected: bool,
    /// `this.join = noop`
    left: bool,
    acks: HashMap<u64, (AckCallback, Option<Timer>)>,
}

impl Socket {
    pub(super) fn new(
        namespace: &Arc<Namespace>,
        client: &Arc<Client>,
        auth: Value,
    ) -> Arc<Socket> {
        let handshake = handshake(client, auth);
        Arc::new(Socket {
            id: generate_id(),
            namespace: Arc::clone(namespace),
            client: Arc::clone(client),
            handshake,
            data: Mutex::new(Value::from_object(Object::new())),
            state: Mutex::default(),
        })
    }

    /// `socket.id`
    pub fn id(&self) -> &str {
        &self.id
    }

    /// `socket.nsp`
    pub fn namespace(&self) -> &Arc<Namespace> {
        &self.namespace
    }

    /// `socket.handshake`: `headers`, `time`, `address`, `xdomain`, `secure`, `issued`,
    /// `url`, `query`, `auth`.
    pub fn handshake(&self) -> &Value {
        &self.handshake
    }

    /// `socket.conn`, one for the sockets of every namespace: `make` gets it with its id.
    pub fn conn(&self, make: impl FnOnce(Connection, &str) -> Value) -> Value {
        let session = &self.client.session;
        session.value(|| make(Connection(Arc::downgrade(session)), &session.id))
    }

    /// `socket.request`, also one: `make` gets its method.
    pub fn request(&self, make: impl FnOnce(&str) -> Value) -> Value {
        let session = &self.client.session;
        session.request_value(|| make(&session.request.head.method))
    }

    /// What `disconnecting` has behind its reason: the message of the error that ended the
    /// connection, if one did.
    pub fn error(&self) -> Option<&str> {
        self.client.session.error()
    }

    /// `socket.handshake.time`: outside UTC the runtime has no text for a local time. It
    /// refuses then, and the object of [`Socket::handshake`] has a value that cannot be
    /// printed or sent.
    pub fn time(&self) -> Result<Value, Thrown> {
        let issued = self.handshake.get(&JsString::from("issued"));
        let Ok(Value::Number(issued)) = issued else {
            return Ok(Value::Undefined);
        };
        date::local_string(issued, true, true).map(|time| Value::str(&time))
    }

    /// `socket.data`
    pub fn data(&self) -> Value {
        lock(&self.data).clone()
    }

    /// `socket.data = value`
    pub fn set_data(&self, value: Value) {
        *lock(&self.data) = value;
    }

    /// `socket.connected`
    pub fn is_connected(&self) -> bool {
        lock(&self.state).connected
    }

    /// `socket.rooms`: a `Set` that changes with what the socket joins and leaves.
    pub fn rooms_set(&self) -> Value {
        self.namespace.rooms_set(&self.id)
    }

    /// The same as a list.
    pub fn rooms(&self) -> Vec<Value> {
        let rooms = self.namespace.rooms_of(&self.id);
        rooms.iter().map(Room::value).collect()
    }

    /// `socket.join(rooms)`: a room or an array of them.
    pub fn join(&self, rooms: &Value) {
        let _turn = super::enter();
        if !lock(&self.state).left {
            self.namespace.join(&self.id, &Room::list(rooms));
        }
    }

    /// `socket.leave(room)`
    pub fn leave(&self, room: &Value) {
        let _turn = super::enter();
        self.namespace.leave(&self.id, &Room::from(room));
    }

    /// `socket.broadcast`, and where `socket.to()` and the like start: everybody else.
    pub fn broadcast(&self, flags: Flags) -> Broadcast {
        Broadcast::from_socket(self, flags)
    }

    /// `socket.emit(event, ...args)`
    pub fn emit(&self, flags: Flags, event: &Value, args: Vec<Value>) -> Result<(), Thrown> {
        let _turn = super::enter();
        let data = event_data(event, args)?;
        self.packet(Kind::Event, None, Some(data), flags)
    }

    /// `socket.emit(event, ...args, callback)`
    pub fn emit_with_ack(
        self: &Arc<Self>,
        flags: Flags,
        event: &Value,
        args: Vec<Value>,
        callback: AckCallback,
    ) -> Result<(), Thrown> {
        let _turn = super::enter();
        let data = event_data(event, args)?;
        let id = self.namespace.next_id();
        let timer = flags.timeout.map(|timeout| {
            let socket = Arc::downgrade(self);
            timers::set(timeout, move || {
                let waits = socket.upgrade().and_then(|socket| socket.forget_ack(id));
                if let Some((callback, _)) = waits {
                    callback(Err(timed_out()));
                }
            })
        });
        lock(&self.state).acks.insert(id, (callback, timer));
        self.packet(Kind::Event, Some(id as f64), Some(data), flags)
    }

    pub(super) fn expect_ack(&self, id: u64, callback: AckCallback) {
        lock(&self.state).acks.insert(id, (callback, None));
    }

    pub(super) fn forget_ack(&self, id: u64) -> Option<(AckCallback, Option<Timer>)> {
        lock(&self.state).acks.remove(&id)
    }

    /// `socket.disconnect(close)`: `close` ends the connection, with the sockets of its
    /// other namespaces.
    pub fn disconnect(self: &Arc<Self>, close: bool) {
        let _turn = super::enter();
        if !self.is_connected() {
            return;
        }
        if close {
            self.client.disconnect();
        } else {
            let _ = self.packet(Kind::Disconnect, None, None, Flags::default());
            self.on_close("server namespace disconnect");
        }
    }

    /// `socket.conn.close()`: ends the connection without a word to its sockets, so the
    /// client connects again by itself.
    pub fn close_connection(&self) {
        let _turn = super::enter();
        self.client.session.close(false);
    }

    fn packet(
        &self,
        kind: Kind,
        id: Option<f64>,
        data: Option<Value>,
        flags: Flags,
    ) -> Result<(), Thrown> {
        let namespace = self.namespace.name().clone();
        let packet = Packet {
            kind,
            namespace,
            id,
            data,
        };
        self.client.packet(&packet, flags)
    }

    pub(super) fn on_connect(&self) {
        lock(&self.state).connected = true;
        self.join(&Value::str(&self.id));
        let data = Value::object(vec![("sid", Value::str(&self.id))]);
        let _ = self.packet(Kind::Connect, None, Some(data), Flags::default());
    }

    /// `_error()`
    pub(super) fn refuse(&self, message: Value, data: Value) {
        let error = Value::object(vec![("message", message), ("data", data)]);
        let _ = self.packet(Kind::ConnectError, None, Some(error), Flags::default());
    }

    /// Whether it has left its namespace, or never got in.
    pub fn has_left(&self) -> bool {
        lock(&self.state).left
    }

    pub(super) fn on_packet(self: &Arc<Self>, packet: Packet) {
        match packet.kind {
            Kind::Event | Kind::BinaryEvent => self.on_event(packet),
            Kind::Ack | Kind::BinaryAck => self.on_ack(packet),
            Kind::Disconnect => self.on_close("client namespace disconnect"),
            Kind::Connect | Kind::ConnectError => {}
        }
    }

    fn on_event(self: &Arc<Self>, packet: Packet) {
        let mut args = match packet.data {
            Some(Value::Array(items)) => items.borrow().clone(),
            _ => Vec::new(),
        };
        let ack = packet.id.map(|id| {
            Ack(Arc::new(Acknowledged {
                socket: Arc::clone(self),
                id,
                sent: Mutex::new(false),
            }))
        });
        let name = if args.is_empty() {
            None
        } else {
            args.remove(0).to_js_string().ok()
        };
        let socket = Arc::clone(self);
        next_tick(move || {
            // An event without a name has no listener.
            if socket.is_connected()
                && let Some(name) = name
                && let Some(gateway) = socket.namespace.gateway()
            {
                gateway.event(&socket, Event { name, args, ack });
            }
        });
    }

    fn on_ack(&self, packet: Packet) {
        let Some(id) = packet.id.filter(|id| *id >= 0.0 && id.fract() == 0.0) else {
            return;
        };
        let Some((callback, timer)) = self.forget_ack(id as u64) else {
            return;
        };
        timers::clear(timer);
        callback(Ok(match packet.data {
            Some(Value::Array(items)) => items.borrow().clone(),
            _ => Vec::new(),
        }));
    }

    /// `_onclose()`
    pub(super) fn on_close(self: &Arc<Self>, reason: &'static str) {
        if !self.is_connected() {
            return;
        }
        let gateway = self.namespace.gateway();
        if let Some(gateway) = &gateway {
            gateway.disconnecting(self, reason);
        }
        self.cleanup();
        self.client.remove(self);
        lock(&self.state).connected = false;
        if let Some(gateway) = &gateway {
            gateway.disconnected(self, reason);
        }
    }

    /// `_cleanup()`
    pub(super) fn cleanup(&self) {
        self.namespace.leave_all(&self.id);
        self.namespace.remove(self);
        lock(&self.state).left = true;
    }
}

/// `buildHandshake()`
fn handshake(client: &Client, auth: Value) -> Value {
    let session = &client.session;
    let head = &session.request.head;
    let now = date::now();
    let time = date::local_string(now, true, true).map_or_else(
        |_| opaque_value("`handshake.time` (socket.io) outside UTC", Arc::new(())),
        |time| Value::str(&time),
    );
    let origin = head.header("origin");
    let address = head.remote_address.as_deref();
    Value::object(vec![
        ("headers", session.headers()),
        ("time", time),
        ("address", address.map_or(Value::Undefined, Value::str)),
        (
            "xdomain",
            Value::Bool(origin.is_some_and(|origin| !origin.is_empty())),
        ),
        ("secure", Value::Bool(false)),
        ("issued", Value::Number(now)),
        ("url", Value::str(&head.original_url)),
        ("query", session.query()),
        ("auth", auth),
    ])
}
