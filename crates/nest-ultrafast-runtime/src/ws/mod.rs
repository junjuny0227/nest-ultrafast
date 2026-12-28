//! WebSockets: a port of `ws` as `WsAdapter` of `@nestjs/platform-ws` uses it (M24).
//!
//! - `handshake`: which gateway a request for an upgrade is for, ws's checks and answers;
//! - `events`: the application's own listeners on a client;
//! - `frames`: a client's bytes to messages, and messages to frames;
//! - `socket`: a client's connection: turns, closing, what waits for the client.
//!
//! The HTTP server gives a request for an upgrade away together with its socket
//! ([`crate::wire`]); from then on the connection is this module's. The application is on
//! the other side of [`Gateway`]: the module calls it with the realm held, one call or
//! more per *turn*, and runs the microtasks when they returned. All messages of one read
//! from the socket come in one [`Batched`], since Node starts the handlers of all of them
//! before any promise goes on.
//!
//! What depends on the installed release is a switch of [`Releases`], computed by the build
//! like those of [`crate::releases`]; no version is read here.

mod events;
mod frames;
mod handshake;
mod socket;

use std::{
    io,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use tokio::{io::AsyncWriteExt, net::TcpListener, net::TcpStream, sync::Notify};

use crate::{
    express::{Outgoing, RequestHead},
    wire::Upgraded,
};

pub(crate) use events::call;
pub use events::{Listener, On};
#[cfg(feature = "socketio")]
pub(crate) use frames::message as frame;
pub use frames::{Message, ProtocolError};
#[cfg(feature = "socketio")]
pub(crate) use handshake::{accept, refusal, request};
pub use socket::{Batched, Client, CloseError, Control, Data, ReadyState, SendOptions};

/// `normalizePath()` of `@nestjs/common`.
pub(crate) fn normalize_path(path: &str) -> String {
    handshake::normalize_path(path)
}

/// The application behind a [`Server`]: a gateway, or several that share a path. Every
/// method runs with the realm held.
pub trait Gateway: Send + Sync {
    /// ws's `connection` event: the client got the answer to `request`, and none of its
    /// messages are read. What it sent with the request follows in the same turn.
    fn connected(&self, client: &Arc<Client>, request: &RequestHead);

    /// The messages of one read from the client's socket. What is not taken is dropped.
    fn messages(&self, client: &Arc<Client>, messages: &mut Batched<'_>);

    /// The client's `close` event, once, after it left [`Server::clients`].
    fn disconnected(&self, client: &Arc<Client>, code: u16, reason: &[u8]);

    /// How many gateways there are, for Node's warning about too many listeners.
    fn count(&self) -> usize {
        1
    }

    /// What the adapter logs, and the client it is about.
    fn report(&self, client: Option<&Arc<Client>>, report: Report);

    /// The callback of [`Client::transmit`]: whether the frame is written.
    #[doc(hidden)]
    fn transmitted(&self, _client: &Arc<Client>, _written: bool) {}
}

/// What `WsAdapter`'s logger writes.
#[derive(Debug)]
pub enum Report {
    /// `error`: a client broke the protocol. Its close frame is sent.
    Failed(ProtocolError),
    /// `warn`: a client was cut off, since too much waited for it.
    Overflow(String),
    /// `error`: a port of a gateway's own could not be opened.
    Listen(io::Error),
}

/// The installed ws and adapter: one switch per difference, `true` when they have the
/// change (the release named, or later).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Releases {
    /// `@nestjs/platform-ws` 12.2.0: a port of gateways with a path answers a request that
    /// is no upgrade with 426; before, it never answers.
    pub answers_426: bool,
    /// `@nestjs/platform-ws` 12.5.0: a `Host` that makes no URL gets a well-formed 400;
    /// before, `HTTP/1.1 400\r\nInvalid URL`.
    pub clean_refusals: bool,
    /// ws 8.22.0: `close()` with a code or a reason that it refuses leaves the client open;
    /// before, the client is closing from then on, although no close frame is sent.
    pub refused_close_stays_open: bool,
    /// ws 8.23.0: a client with 60 pongs that are not written yet is cut off at its next
    /// ping, and a ping to a closing client does nothing; before, there is no limit, and
    /// such a ping counts in `bufferedAmount`.
    pub pong_limit: bool,
    /// ws 8.23.2: `Sec-WebSocket-Version` is `13` or `8` as written; before, as a number
    /// (`13.0`).
    pub exact_version: bool,
    /// ws 8.23.3: the 426 of a server that ws makes has `Connection: Upgrade` and
    /// `Upgrade: websocket`. The adapter makes that server itself since
    /// [`Releases::cuts_own_ports`], and its 426 never has them.
    pub upgrade_on_426: bool,
    /// ws 8.23.4: the 405 has `Allow: GET`.
    pub allow_on_405: bool,
    /// `@nestjs/platform-ws` 12.7.0: after a message is handled, a ping tells when what an
    /// exception filter sent is written ([`Client::handled`]).
    pub probes_send_buffer: bool,
    /// `@nestjs/platform-ws` 12.7.0: a gateway's own port closes every connection that is
    /// no WebSocket when the application closes; before, it waits for the busy ones.
    pub cuts_own_ports: bool,
}

impl Releases {
    pub const LATEST: Releases = Releases {
        answers_426: true,
        clean_refusals: true,
        refused_close_stays_open: true,
        pong_limit: true,
        exact_version: true,
        upgrade_on_426: true,
        allow_on_405: true,
        probes_send_buffer: true,
        cuts_own_ports: true,
    };
}

/// The options of a gateway that reach ws, with the adapter's defaults
/// (`@nestjs/platform-ws` 12.5.0 and later: a message may have 1 MiB; before, 100 MiB).
#[derive(Clone, Copy, Debug)]
pub struct Options {
    /// `maxPayload`, 0 for no limit.
    pub max_payload: u64,
    /// `closeTimeout`: how long a client may take to answer a close frame.
    pub close_timeout: Duration,
    /// The adapter's `maxSendBufferSize`, 0 for no limit.
    pub max_send_buffer: usize,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            max_payload: 1024 * 1024,
            close_timeout: Duration::from_secs(30),
            max_send_buffer: 128 * 1024 * 1024,
        }
    }
}

/// ws's `WebSocketServer`, which `@WebSocketServer()` gives to a gateway.
pub struct Server {
    gateway: Arc<dyn Gateway>,
    options: Options,
    /// ws's `maxBufferedChunks`.
    max_chunks: usize,
    releases: Releases,
    clients: Mutex<Vec<Arc<Client>>>,
    closed: AtomicBool,
    left: Notify,
}

impl Server {
    pub fn new(gateway: Arc<dyn Gateway>, options: Options, releases: Releases) -> Arc<Server> {
        Server::with_max_chunks(gateway, options, releases, frames::MAX_BUFFERED_CHUNKS)
    }

    pub(crate) fn with_max_chunks(
        gateway: Arc<dyn Gateway>,
        options: Options,
        releases: Releases,
        max_chunks: usize,
    ) -> Arc<Server> {
        Arc::new(Server {
            gateway,
            options,
            max_chunks,
            releases,
            clients: Mutex::new(Vec::new()),
            closed: AtomicBool::new(false),
            left: Notify::new(),
        })
    }

    /// Goes on with a connection whose request was accepted, for as long as it lasts:
    /// `head` is the answer. For a server that took the request itself (engine.io).
    #[cfg(feature = "socketio")]
    pub(crate) async fn serve(
        self: Arc<Server>,
        request: &RequestHead,
        head: String,
        upgraded: Upgraded,
    ) {
        let Upgraded {
            socket,
            ended,
            behind,
            body,
            ..
        } = upgraded;
        let client = {
            let _realm = crate::realm::enter();
            let client = Client::new(self, socket, String::new(), ended);
            client.connect(request, head, behind);
            client
        };
        socket::run(client, body).await;
    }

    fn connected(&self) -> MutexGuard<'_, Vec<Arc<Client>>> {
        self.clients.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// `server.clients`, in the order they connected.
    pub fn clients(&self) -> Vec<Arc<Client>> {
        self.connected().clone()
    }

    fn remember(&self, client: &Arc<Client>) {
        self.connected().push(Arc::clone(client));
    }

    fn forget(&self, client: &Arc<Client>) {
        self.connected().retain(|other| !Arc::ptr_eq(other, client));
        self.left.notify_waiters();
    }

    /// Once no client is connected any more.
    async fn empty(&self) {
        loop {
            let left = self.left.notified();
            tokio::pin!(left);
            left.as_mut().enable();
            if self.connected().is_empty() {
                return;
            }
            left.await;
        }
    }
}

/// Clients whose sockets were destroyed, until each had its `close` event.
static CLOSING: Mutex<Vec<Arc<Client>>> = Mutex::new(Vec::new());

/// Gives `client` its `close` event after the code that runs now, and the last of several
/// first, as libuv closes the handles of one iteration.
fn closing(client: Arc<Client>) {
    let list = || CLOSING.lock().unwrap_or_else(PoisonError::into_inner);
    list().push(client);
    crate::io::runtime().spawn_blocking(move || {
        let _realm = crate::realm::enter();
        let clients = std::mem::take(&mut *list());
        for client in clients.into_iter().rev() {
            client.closed();
        }
    });
}

/// Who gets the upgrades of one HTTP server.
#[derive(Clone)]
pub enum Endpoint {
    /// A port of a gateway's own without a `path`: ws's own server, which looks at no path.
    Any(Arc<Server>),
    /// The application's port, or another that gateways with a `path` share: the first
    /// with the request's path gets it.
    Paths {
        servers: Vec<(String, Arc<Server>)>,
        releases: Releases,
    },
    /// Socket.IO servers, which also answer requests that are no upgrade.
    #[cfg(feature = "socketio")]
    SocketIo(crate::socketio::Attached),
}

impl Endpoint {
    /// `servers`: each with its gateway's `path` as written, empty for none.
    pub fn paths(servers: Vec<(String, Arc<Server>)>, releases: Releases) -> Endpoint {
        let servers = servers
            .into_iter()
            .map(|(path, server)| (handshake::normalize_path(&path), server))
            .collect();
        Endpoint::Paths { servers, releases }
    }

    fn servers(&self) -> Vec<&Arc<Server>> {
        match self {
            Endpoint::Any(server) => vec![server],
            Endpoint::Paths { servers, .. } => servers.iter().map(|(_, server)| server).collect(),
            #[cfg(feature = "socketio")]
            Endpoint::SocketIo(_) => Vec::new(),
        }
    }

    /// What a request that is no upgrade gets on a port of its own: nothing (`None`), or a
    /// 426, which says with `true` in its headers what to upgrade to.
    pub(crate) fn answers(&self) -> Option<bool> {
        match self {
            Endpoint::Any(server) => {
                let releases = server.releases;
                Some(releases.upgrade_on_426 && !releases.cuts_own_ports)
            }
            Endpoint::Paths { releases, .. } => releases.answers_426.then_some(false),
            #[cfg(feature = "socketio")]
            Endpoint::SocketIo(_) => Some(false),
        }
    }

    /// Whether requests for an upgrade are its own.
    pub(crate) fn hears_upgrades(&self) -> bool {
        #[cfg(feature = "socketio")]
        if let Endpoint::SocketIo(attached) = self {
            return attached.hears_upgrades();
        }
        true
    }

    /// The Socket.IO servers behind this endpoint.
    #[cfg(feature = "socketio")]
    pub(crate) fn socketio(&self) -> Option<&crate::socketio::Attached> {
        match self {
            Endpoint::SocketIo(attached) => Some(attached),
            _ => None,
        }
    }

    /// Whether the port closes the connections that are no WebSocket with the application.
    pub(crate) fn cuts_connections(&self) -> bool {
        self.servers()
            .iter()
            .any(|server| server.releases.cuts_own_ports)
    }

    /// Takes a request for an upgrade, for as long as the connection lasts.
    pub(crate) async fn upgrade(&self, upgraded: Upgraded, remote_address: String) {
        #[cfg(feature = "socketio")]
        if let Endpoint::SocketIo(attached) = self {
            return attached.upgrade(upgraded, remote_address).await;
        }
        let Upgraded {
            head,
            socket,
            ended,
            behind,
            body,
        } = upgraded;
        let Some(request) = handshake::request(&head, remote_address) else {
            let answer = "HTTP/1.1 400 Bad Request\r\nConnection: close\r\n\r\n";
            return refuse(socket, answer).await;
        };
        let server = match self {
            Endpoint::Any(server) => server,
            Endpoint::Paths { servers, releases } => {
                let Some(pathname) = handshake::pathname(&request) else {
                    return refuse(socket, handshake::bad_url(*releases)).await;
                };
                match servers.iter().find(|(path, _)| *path == pathname) {
                    Some((_, server)) => server,
                    // `socket.destroy()`
                    None => return,
                }
            }
            #[cfg(feature = "socketio")]
            Endpoint::SocketIo(_) => unreachable!("Socket.IO took the request"),
        };
        let accepted = match handshake::accept(&request, server.releases) {
            Ok(accepted) => accepted,
            Err(answer) => return refuse(socket, &answer).await,
        };
        let connected = {
            // `close()` holds the realm too: it sees the client, or the client sees it.
            let _realm = crate::realm::enter();
            if server.closed.load(Ordering::SeqCst) {
                Err(socket)
            } else {
                let client = Client::new(Arc::clone(server), socket, accepted.protocol, ended);
                client.connect(&request, accepted.head, behind);
                Ok(client)
            }
        };
        match connected {
            Ok(client) => socket::run(client, body).await,
            Err(socket) => {
                let answer = handshake::refusal(503, "Service Unavailable", "");
                refuse(socket, &answer).await;
            }
        }
    }
}

/// What a port of the gateways' own answers to any other request ([`Endpoint::answers`]).
pub(crate) fn upgrade_required(names_it: bool) -> Outgoing {
    let body = "Upgrade Required";
    let length = body.len().to_string();
    let mut headers = vec![("Content-Length", &*length), ("Content-Type", "text/plain")];
    if names_it {
        headers.insert(0, ("Connection", "Upgrade"));
        headers.push(("Upgrade", "websocket"));
    }
    let own = |(name, value): (&str, &str)| (name.to_owned(), value.to_owned());
    Outgoing {
        status: 426,
        headers: headers.into_iter().map(own).collect(),
        body: body.into(),
    }
}

/// `socket.end(answer)`, and the socket is destroyed when that is written.
pub(crate) async fn refuse(mut socket: TcpStream, answer: &str) {
    if socket.write_all(answer.as_bytes()).await.is_ok() {
        let _ = socket.shutdown().await;
    }
}

/// A port that gateways open themselves.
pub struct OwnPort {
    pub port: u16,
    /// The `host` option.
    pub host: Option<String>,
    pub endpoint: Endpoint,
}

/// The gateways of an application.
#[derive(Default)]
pub struct Setup {
    /// Those on the application's own port, if there are any.
    pub shared: Option<Endpoint>,
    pub own: Vec<OwnPort>,
}

/// A port of [`Setup::own`] that is open.
pub(crate) struct Listening {
    pub(crate) listener: TcpListener,
    pub(crate) endpoint: Arc<Endpoint>,
}

impl Setup {
    /// Opens the ports, in their order. One without a `path` that cannot be opened is only
    /// logged, as ws's `error` event is; for another Node has no listener, so the start
    /// fails.
    pub(crate) async fn listen(&self) -> io::Result<Vec<Listening>> {
        let mut open = Vec::new();
        for own in &self.own {
            let endpoint = Arc::new(own.endpoint.clone());
            match crate::server::listen(own.port, own.host.as_deref()).await {
                Ok(listener) => open.push(Listening { listener, endpoint }),
                Err(error) => match &own.endpoint {
                    Endpoint::Any(server) => {
                        let _realm = crate::realm::enter();
                        server.gateway.report(None, Report::Listen(error));
                    }
                    _ => return Err(error),
                },
            }
        }
        Ok(open)
    }

    /// `SocketModule.close()`: no client gets in any more, and those that are connected are
    /// cut off without a close frame. Ready when each had its `close` event.
    ///
    /// Socket.IO closes the HTTP server itself, in the same turn: `stops` is called then,
    /// for the servers of the gateways' own ports (`false`) and that of the application.
    pub async fn close(&self, stops: impl Fn(bool) + Send + 'static) {
        let own = self.own.iter().map(|own| &own.endpoint);
        let servers = self.shared.iter().chain(own).flat_map(Endpoint::servers);
        let servers = servers.map(Arc::clone).collect::<Vec<_>>();
        let cut = servers.clone();
        #[cfg(feature = "socketio")]
        let (shared, own) = {
            let own = self.own.iter().filter_map(|own| own.endpoint.socketio());
            let shared = self.shared.as_ref().and_then(Endpoint::socketio);
            (shared.cloned(), own.cloned().collect::<Vec<_>>())
        };
        let cut = tokio::task::spawn_blocking(move || {
            // One turn, so that nobody's `close` event comes before all are cut off.
            let _realm = crate::realm::enter();
            for server in &cut {
                server.closed.store(true, Ordering::SeqCst);
                for client in server.clients() {
                    client.terminate();
                }
            }
            #[cfg(feature = "socketio")]
            if shared.is_some() || !own.is_empty() {
                let (has_shared, has_own) = (shared.is_some(), !own.is_empty());
                // Behind an `await`, so what `process.nextTick()` defers comes later.
                crate::js::promise::queue_microtask(move || {
                    let forced = crate::server::forces_close();
                    if let Some(shared) = shared.as_ref().filter(|_| !forced) {
                        shared.close();
                    }
                    own.iter().for_each(|own| own.close());
                    if let Some(shared) = shared.filter(|_| forced) {
                        shared.cut();
                    }
                });
                crate::js::run_microtasks();
                if has_own {
                    stops(false);
                }
                if has_shared {
                    stops(true);
                }
            }
            #[cfg(not(feature = "socketio"))]
            drop(stops);
        });
        cut.await.expect("cutting clients off does not fail");
        for server in servers {
            server.empty().await;
        }
    }
}
