//! Socket.IO: a port of engine.io 6.6.13, socket.io 4.8.4, their parsers and the in-memory
//! adapter, as `IoAdapter` of `@nestjs/platform-socket.io` uses them (M24).
//!
//! - `http`: which requests are a server's, in front of Express, and their answers;
//! - `engine`: sessions over a transport: checks, heartbeats, the upgrade; `polling`: the
//!   transport over requests, the other is [`crate::ws`]; `packet`: its packets;
//! - `parser`: Socket.IO's packets in engine.io's messages, attachments included;
//! - `client`, `socket`, `namespace`: who is connected where, rooms and broadcasts;
//! - `bundle`, `encoding`: the browser's client that a server gives out, and compression;
//! - `options`: what `@WebSocketGateway()` takes.
//!
//! # The edge towards application code
//!
//! An application makes a [`Server`] for each port and path, listens to its namespaces
//! ([`Namespace::listen`]) and hands the servers to the HTTP server as an endpoint of
//! [`crate::ws::Setup`] ([`Attached`]). From then on this module calls [`Gateway`].
//!
//! Every call has the realm, and is part of a *turn*: one read from a WebSocket, one
//! request that brought packets, one timer. As in Node, the packets of a turn are decoded
//! first; their events come one by one in `process.nextTick()`, and the promises the
//! handlers wait for go on when all handlers of the turn were called. The turn's
//! microtasks run in here: a gateway never runs them.
//!
//! [`Server`], [`Namespace`], [`Broadcast`], [`Socket`] and [`Ack`] may be used by any
//! thread, and from inside any call. They take the realm themselves, and do before they
//! return what socket.io does before it returns: the packet is encoded (so later changes to
//! a value do not show, and what cannot be written throws), rooms have changed, and a
//! `disconnect()` has called [`Gateway::disconnected`]. Bytes go to a WebSocket at once if
//! nothing waits in front of them. One thing is left to `process.nextTick()`: a transport
//! that sent something is writable again only then, so a `volatile` packet behind another
//! one of the same turn is dropped. A call from a thread that is in no turn is a turn of
//! its own; [`turn`] makes one of several.

mod bundle;
mod client;
mod encoding;
mod engine;
mod http;
mod namespace;
mod options;
mod ordered;
mod packet;
mod parser;
mod polling;
mod socket;
mod timers;

use std::sync::{Arc, Mutex};

use crate::{
    js::{promise::queue_microtask, run_microtasks},
    realm,
};
use engine::{Engine, lock};

pub use client::Flags;
pub use http::Attached;
pub(crate) use http::{Answer, respond};
pub use namespace::{Broadcast, BroadcastCallback, Namespace, Room};
pub use options::{Cookie, Options, TransportName};
pub use socket::{Ack, AckCallback, Connection as Conn, Event, Socket};

#[doc(hidden)]
pub mod probe {
    //! The parsers alone, for `tests/socketio.rs`.
    pub use super::{
        encoding::{Encoding, preferred},
        parser::probe::*,
    };
}

/// What [`Gateway::admit`] ends with.
pub type Admitted = Box<dyn FnOnce(Option<Refusal>) + Send>;

/// The error of a middleware: its `message` and its `data`.
pub type Refusal = (crate::Value, crate::Value);

/// The application behind a [`Namespace`]: a gateway, or several that share it.
pub trait Gateway: Send + Sync {
    /// The middleware of the namespace (`use()`): `done` gets what it refuses the client
    /// with, the `message` and the `data` of its error.
    fn admit(&self, _socket: &Arc<Socket>, done: Admitted) {
        done(None);
    }

    /// The client of an [`admit`](Gateway::admit) does not connect.
    fn turned_away(&self, _socket: &Arc<Socket>) {}

    /// The `connection` event: the client was sent its connect packet.
    fn connected(&self, socket: &Arc<Socket>);

    /// An event of a client. One that nobody handles gets no answer.
    fn event(&self, socket: &Arc<Socket>, event: Event);

    /// The `error` event: a client sent what is no packet, and is closed next. (Only
    /// `@SubscribeMessage('error')` hears it, with an `Error` of this message.)
    fn failed(&self, _socket: &Arc<Socket>, _message: &str) {}

    /// The `disconnecting` event: the socket is still in its rooms.
    fn disconnecting(&self, _socket: &Arc<Socket>, _reason: &'static str) {}

    /// The `disconnect` event, once, after the socket left its rooms and its namespace.
    fn disconnected(&self, socket: &Arc<Socket>, reason: &'static str);
}

/// The installed packages: one switch per difference, `true` when they have the change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Releases {
    /// socket.io-parser 4.2.8: a packet without its payload is refused like one with a wrong
    /// one, a payload that is no JSON counts as none, and there are limits on how many
    /// elements an event has (100) and how deep attachments lie (100).
    pub strict_payloads: bool,
}

impl Releases {
    pub const LATEST: Releases = Releases {
        strict_payloads: true,
    };
}

/// `Server` of socket.io, which `@WebSocketServer()` gives to a gateway without a
/// `namespace` (its methods are those of the namespace `/`: [`Server::of`]).
pub struct Server {
    engine: Arc<Engine>,
    namespaces: Mutex<Vec<Arc<Namespace>>>,
}

impl Server {
    pub fn new(options: Options) -> Arc<Server> {
        let server = Arc::new(Server {
            engine: Engine::new(options),
            namespaces: Mutex::default(),
        });
        let _ = server.engine.server.set(Arc::downgrade(&server));
        server.of("/");
        server
    }

    fn hears_upgrades(&self) -> bool {
        let transports = &self.engine.options.transports;
        transports.contains(&TransportName::WebSocket)
    }

    /// How many clients engine.io has (`server.engine.clientsCount`).
    pub fn clients_count(&self) -> usize {
        self.engine.count()
    }
}

/// The realm for a call of application code. From a thread that is in no turn the call is
/// a turn of its own: what it leaves to `process.nextTick()` and to promises runs behind it.
struct Entered {
    outermost: bool,
    _realm: realm::Guard,
}

fn enter() -> Entered {
    Entered {
        outermost: !realm::is_entered(),
        _realm: realm::enter(),
    }
}

impl Drop for Entered {
    fn drop(&mut self) {
        if self.outermost && !std::thread::panicking() {
            run_microtasks();
        }
    }
}

/// Runs `job` as one turn: with the realm, and then what it left to `process.nextTick()`
/// and to promises. Part of the turn this thread is in, if it is in one.
pub fn turn<T>(job: impl FnOnce() -> T) -> T {
    let _turn = enter();
    job()
}

impl Attached {
    /// `SocketModule.close()` in a turn of its caller's: the sockets hear that the server
    /// shuts down, then the connections are closed. The HTTP server waits for them.
    pub(crate) fn close(&self) {
        for server in self.servers() {
            let namespaces = lock(&server.namespaces).clone();
            for namespace in namespaces {
                namespace.shut_down();
            }
        }
        for server in self.servers() {
            let engine = Arc::clone(&server.engine);
            // `await Promise.allSettled(...)` over what is settled already.
            queue_microtask(|| queue_microtask(|| queue_microtask(move || engine.close())));
        }
    }

    /// `forceCloseConnections`: `IoAdapter` leaves the server alone, and the HTTP server
    /// destroys the sockets.
    pub(crate) fn cut(&self) {
        for server in self.servers() {
            server.engine.cut();
        }
    }
}
