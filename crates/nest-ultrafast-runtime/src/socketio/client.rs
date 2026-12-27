//! `Client` of socket.io: one session of engine.io, and its sockets in the namespaces.

use std::sync::{Arc, Mutex};

use super::{
    Server,
    engine::{Ready, Session, lock},
    options::namespace_name,
    ordered::Ordered,
    packet::Data,
    parser::{self, Decoder, Kind, Packet},
    socket::Socket,
    timers::{self, Timer},
};
use crate::{
    Thrown, Value,
    js::{JsString, Object, promise::next_tick},
};

/// How a packet is sent.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Flags {
    /// Dropped if the transport is busy, or no request waits.
    pub volatile: bool,
    /// `compress(false)`: a polling body with only such packets is not compressed.
    pub uncompressed: bool,
    /// How long an acknowledgement is waited for, in milliseconds.
    pub timeout: Option<f64>,
}

pub(super) struct Client {
    pub(super) server: Arc<Server>,
    pub(super) session: Arc<Session>,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    /// By their ids, and by the names of their namespaces.
    sockets: Ordered<String, Arc<Socket>>,
    namespaces: Vec<(JsString, Arc<Socket>)>,
    decoder: Decoder,
    connect_timeout: Option<Timer>,
}

impl Client {
    pub(super) fn new(server: &Arc<Server>, session: &Arc<Session>) -> Arc<Client> {
        let client = Arc::new(Client {
            server: Arc::clone(server),
            session: Arc::clone(session),
            state: Mutex::default(),
        });
        let timed = Arc::downgrade(&client);
        let timeout = server.engine.options.connect_timeout;
        let timer = timers::set(timeout, move || {
            if let Some(client) = timed.upgrade()
                && lock(&client.state).namespaces.is_empty()
            {
                client.close();
            }
        });
        lock(&client.state).connect_timeout = Some(timer);
        client
    }

    fn sockets(&self) -> Vec<Arc<Socket>> {
        lock(&self.state).sockets.values().cloned().collect()
    }

    /// The `data` event of the session.
    pub(super) fn on_data(self: &Arc<Self>, data: Option<Data>) {
        let releases = self.server.engine.options.releases;
        let decoded = lock(&self.state).decoder.add(data, releases);
        match decoded {
            Ok(None) => {}
            Ok(Some(packet)) => self.on_decoded(packet),
            Err(message) => {
                for socket in self.sockets() {
                    if let Some(gateway) = socket.namespace.gateway() {
                        gateway.failed(&socket, &message);
                    }
                }
                self.session.close(false);
            }
        }
    }

    fn on_decoded(self: &Arc<Self>, packet: Packet) {
        let socket = {
            let state = lock(&self.state);
            let found = state.namespaces.iter();
            let mut found = found.filter(|(name, _)| *name == packet.namespace);
            found.next().map(|(_, socket)| Arc::clone(socket))
        };
        match (socket, packet.kind) {
            (None, Kind::Connect) => self.connect(packet),
            (Some(socket), kind) if !matches!(kind, Kind::Connect | Kind::ConnectError) => {
                next_tick(move || socket.on_packet(packet));
            }
            _ => self.close(),
        }
    }

    fn connect(self: &Arc<Self>, packet: Packet) {
        let Some(namespace) = self.server.namespace(&packet.namespace) else {
            let mut error = Object::new();
            let message = Value::str("Invalid namespace");
            error.set(JsString::from("message"), message);
            let refused = Packet {
                kind: Kind::ConnectError,
                id: None,
                data: Some(Value::from_object(error)),
                namespace: packet.namespace,
            };
            let _ = self.packet(&refused, Flags::default());
            return;
        };
        let auth = packet
            .data
            .unwrap_or_else(|| Value::from_object(Object::new()));
        namespace.add(self, auth);
    }

    /// A socket got its connect packet.
    pub(super) fn connected(&self, socket: &Arc<Socket>) {
        let timer = {
            let mut state = lock(&self.state);
            state.sockets.set(&socket.id, Arc::clone(socket));
            let name = socket.namespace.name();
            match state.namespaces.iter_mut().find(|(other, _)| other == name) {
                Some((_, slot)) => *slot = Arc::clone(socket),
                None => state.namespaces.push((name.clone(), Arc::clone(socket))),
            }
            state.connect_timeout.take()
        };
        timers::clear(timer);
    }

    /// `_disconnect()`: every socket, then the connection.
    pub(super) fn disconnect(&self) {
        for socket in self.sockets() {
            socket.disconnect(false);
        }
        lock(&self.state).sockets = Ordered::default();
        self.close();
    }

    pub(super) fn remove(&self, socket: &Socket) {
        let mut state = lock(&self.state);
        if state.sockets.remove(&socket.id).is_some() {
            let name = socket.namespace.name();
            state.namespaces.retain(|(other, _)| other != name);
        }
    }

    pub(super) fn close(&self) {
        if self.session.ready() == Ready::Open {
            self.session.close(false);
            self.on_close("forced server close");
        }
    }

    pub(super) fn packet(&self, packet: &Packet, flags: Flags) -> Result<(), Thrown> {
        if self.session.ready() == Ready::Open {
            self.write(&parser::encode(packet)?, flags);
        }
        Ok(())
    }

    /// `writeToEngine()`
    pub(super) fn write(&self, messages: &[Data], flags: Flags) {
        if flags.volatile && !self.session.transport().is_writable() {
            return;
        }
        for message in messages {
            self.session.write(message.clone(), !flags.uncompressed);
        }
    }

    /// The session closed, or [`Client::close`] does not wait for that.
    pub(super) fn on_close(&self, reason: &'static str) {
        self.session.leave();
        let timer = lock(&self.state).connect_timeout.take();
        timers::clear(timer);
        for socket in self.sockets() {
            socket.on_close(reason);
        }
        let mut state = lock(&self.state);
        let sockets = std::mem::take(&mut state.sockets);
        state.decoder.destroy();
        drop(state);
        drop(sockets);
    }
}

impl Server {
    /// `of(name)` for a namespace that is there.
    pub(super) fn namespace(&self, name: &JsString) -> Option<Arc<super::Namespace>> {
        let namespaces = lock(&self.namespaces);
        let found = namespaces.iter().find(|namespace| namespace.name() == name);
        found.cloned()
    }

    /// `server.of(name)`: made if it is new.
    pub fn of(self: &Arc<Self>, name: &str) -> Arc<super::Namespace> {
        let name = namespace_name(name);
        if let Some(namespace) = self.namespace(&name) {
            return namespace;
        }
        let namespace = super::Namespace::new(self, name);
        lock(&self.namespaces).push(Arc::clone(&namespace));
        namespace
    }
}
