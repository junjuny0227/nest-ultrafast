//! The HTTP/1.1 listener (hyper on a multi-threaded tokio runtime).

use std::{
    convert::Infallible,
    future::Future,
    io,
    net::{IpAddr, SocketAddr},
    pin::Pin,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    task::{Context, Poll},
    time::Duration,
};

use bytes::Bytes;
use http_body_util::Full;
use hyper::{
    Request, Response, body::Incoming, ext::ReasonPhrase, server::conn::http1, service::service_fn,
};
use hyper_util::rt::TokioIo;
use tokio::net::{TcpListener, TcpStream};

use tokio::{sync::watch, task::JoinSet};

use crate::{
    App, Route,
    app::{Shutdown, StartFailure},
    cors,
    di::ShutdownPhase,
    dispatch::{self, Dispatched, NotFound, Stage, Step},
    express::RequestHead,
    fastify,
    js::JsString,
    middleware::Layer,
    payload::{Broken, Payload, Read, Unread},
    signal,
    wire::{self, Change, LENGTH_MARKER, Talk},
    ws,
};

/// Listens and serves until the process is stopped (`Ok(None)`), or, when the code after
/// `app.listen()` failed, `Ok(Some(status))`: the status the process ends with.
pub(crate) fn serve(mut app: App, port: u16, host: Option<String>) -> io::Result<Option<u8>> {
    // A timer callback's uncaught exception ended the process while it started.
    if let Some(status) = crate::boot::exiting() {
        return Ok(Some(status));
    }
    crate::io::runtime().block_on(async move {
        // Before a port is open, as Nest does: whoever sees one open may send the signal.
        let signals = shutdown_signals(&app)?;
        let websockets = WebSockets::start(app.websockets.take()).await?;
        let listeners = bind(&app, port, host.as_deref()).await?;
        eprintln!("nest-ultrafast: listening on port {port}");
        // Before @nestjs/core 12.1.1, the server's `listen()` callback flushes the lines
        // `bufferLogs` kept: a throw there is an uncaught exception (status 1).
        if !crate::releases::get().listen_flush
            && let Err(thrown) = crate::log::flush()
        {
            if let crate::Thrown::Exit(status) = thrown {
                return Ok(Some(status));
            }
            eprintln!(
                "nest-ultrafast: {}",
                crate::boot::listen_flush_threw(&thrown)
            );
            return Ok(Some(1));
        }
        if let Some(listening) = app.listening {
            let url = format!("http://{}", url_host(listeners[0].local_addr()?));
            let _realm = crate::realm::enter();
            let outcome = listening(&url);
            crate::js::run_microtasks();
            match outcome {
                Ok(_) => {}
                // Nest's `ExceptionsZone` ended the process, its lines written.
                Err(crate::Thrown::Exit(status)) => return Ok(Some(status)),
                Err(thrown) => {
                    eprintln!("nest-ultrafast: bootstrap() threw {}", thrown.report());
                    // Without a `.catch()` handler nothing handles the rejection: Node
                    // prints it and exits with status 1; the handler's `process.exit()`
                    // otherwise.
                    crate::app::run_failure_handler();
                    return Ok(Some(
                        app.start_failure
                            .map_or(1, |StartFailure { status }| status),
                    ));
                }
            }
        }
        let adapter = Adapter::new(
            app.fastify,
            app.routes,
            app.layers,
            app.not_found,
            app.stages,
            app.cors,
        );
        accept_loop(
            Arc::new(adapter),
            listeners,
            app.shutdown,
            signals,
            websockets,
        )
        .await
    })
}

/// `forceCloseConnections: true` of `NestFactory.create()`: ExpressAdapter's
/// `closeOpenConnections()` destroys every open connection when the application closes,
/// before `server.close()`, so a response still on its way (an event stream) is cut off
/// instead of awaited.
static FORCE_CLOSE: AtomicBool = AtomicBool::new(false);

pub fn force_close_connections() {
    FORCE_CLOSE.store(true, Ordering::Relaxed);
}

#[cfg(feature = "socketio")]
pub(crate) fn forces_close() -> bool {
    FORCE_CLOSE.load(Ordering::Relaxed)
}

/// The application shuts down, and the installed ExpressAdapter closes the connection of
/// every response from now on (`markShuttingDown()`,
/// [`crate::releases::Releases::closes_on_shutdown`]).
static CLOSES: AtomicBool = AtomicBool::new(false);

/// The server a bootstrap run as application code started (`app.listen()`), until the
/// process ends.
static SERVED: std::sync::Mutex<Option<tokio::task::JoinHandle<io::Result<Option<u8>>>>> =
    std::sync::Mutex::new(None);

/// `server.listen(port, host)` from `app.listen()` in bootstrap code: binds, then serves
/// on the runtime while that code goes on. The URL `app.getUrl()` resolves to.
pub(crate) fn start(mut app: App, port: u16, host: Option<String>) -> io::Result<String> {
    let signals = crate::io::block_on(async { shutdown_signals(&app) })?;
    let websockets = crate::io::block_on(WebSockets::start(app.websockets.take()))?;
    let listeners = crate::io::block_on(bind(&app, port, host.as_deref()))?;
    eprintln!("nest-ultrafast: listening on port {port}");
    let url = format!("http://{}", url_host(listeners[0].local_addr()?));
    let adapter = Adapter::new(
        app.fastify,
        app.routes,
        app.layers,
        app.not_found,
        app.stages,
        app.cors,
    );
    let serves = accept_loop(
        Arc::new(adapter),
        listeners,
        app.shutdown,
        signals,
        websockets,
    );
    let task = crate::io::runtime().spawn(serves);
    *SERVED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(task);
    Ok(url)
}

/// Serves what [`start`] started until the process is stopped; `None` when nothing
/// listens. A process that ended on its own ([`crate::boot::ended`]) has its status in
/// [`crate::boot::exiting`].
pub(crate) fn served() -> Option<io::Result<()>> {
    let task = SERVED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .take()?;
    Some(
        crate::io::runtime()
            .block_on(task)
            .unwrap_or_else(|error| Err(io::Error::other(error)))
            .map(|_| ()),
    )
}

/// Nest's HTTP adapter: what answers the requests. This is the one place where the server
/// tells Express ([`dispatch`]) from Fastify ([`fastify`]).
enum Adapter {
    Express {
        routes: Vec<Route>,
        layers: Vec<Box<dyn Layer>>,
        not_found: NotFound,
        stages: Vec<Stage>,
    },
    Fastify(Arc<fastify::Service>),
    /// A port that gateways opened themselves: it is there for upgrades, and tells every
    /// other request so, or nothing ([`ws::Endpoint::answers`]).
    UpgradesOnly {
        answers: Option<bool>,
    },
}

impl Adapter {
    fn new(
        fastify: Option<fastify::Setup>,
        routes: Vec<Route>,
        layers: Vec<Box<dyn Layer>>,
        not_found: NotFound,
        stages: Option<Vec<Stage>>,
        cors: Option<cors::Cors>,
    ) -> Adapter {
        match fastify {
            Some(setup) => Adapter::Fastify(Arc::new(fastify::Service::new(setup, routes))),
            None => Adapter::Express {
                routes,
                layers,
                not_found,
                stages: stages.unwrap_or_else(|| dispatch::default_stages(cors)),
            },
        }
    }

    /// The request on its way through the application; `unread` is its body.
    fn exchange<'a>(&'a self, head: &'a RequestHead, unread: Option<Unread>) -> Exchange<'a> {
        match self {
            Adapter::Express {
                routes,
                layers,
                not_found,
                stages,
            } => Exchange::Express(Box::new(dispatch::Exchange::new(
                dispatch::Service {
                    routes,
                    layers,
                    not_found,
                    stages,
                },
                head,
                unread,
            ))),
            Adapter::Fastify(service) => Exchange::Fastify(fastify::Exchange::new(service, head)),
            Adapter::UpgradesOnly { answers } => Exchange::UpgradesOnly(*answers == Some(true)),
        }
    }

    /// What Node writes to the socket before it closes it on bytes its HTTP parser
    /// refuses: its own answer (Express), or that of Fastify's `clientErrorHandler`, which
    /// Fastify sets on its main server only, not on those of `localhost`'s other addresses.
    fn last_word(&self, main: bool, status: u16) -> Vec<u8> {
        let reason = match status {
            408 => "Request Timeout",
            413 => "Payload Too Large",
            431 => "Request Header Fields Too Large",
            _ => "Bad Request",
        };
        if !main || !self.is_fastify() {
            return format!("HTTP/1.1 {status} {reason}\r\nConnection: close\r\n\r\n").into_bytes();
        }
        let (status, reason, message) = match status {
            408 => (408, reason, "Client Timeout"),
            431 => (431, reason, "Exceeded maximum allowed HTTP header size"),
            _ => (400, "Bad Request", "Client Error"),
        };
        let body = format!(r#"{{"error":"{reason}","message":"{message}","statusCode":{status}}}"#);
        format!(
            "HTTP/1.1 {status} {reason}\r\nContent-Length: {}\r\nContent-Type: application/json\r\n\r\n{body}",
            body.len()
        )
        .into_bytes()
    }

    /// Express writes header names as they are set (`Content-Type`), Fastify lower-cased.
    fn title_case(&self) -> bool {
        !self.is_fastify()
    }

    fn is_fastify(&self) -> bool {
        matches!(self, Adapter::Fastify(_))
    }
}

/// A request on its way through the application on either adapter.
enum Exchange<'a> {
    Express(Box<dispatch::Exchange<'a>>),
    Fastify(fastify::Exchange<'a>),
    /// [`ws::upgrade_required`]
    UpgradesOnly(bool),
}

impl Exchange<'_> {
    fn run(&mut self, read: Option<Read>) -> Step {
        match self {
            Exchange::Express(exchange) => exchange.run(read),
            Exchange::Fastify(exchange) => match exchange.run(read) {
                Ok((dispatched, routed)) => Step::Answer {
                    dispatched,
                    set_by_cors: Vec::new(),
                    routed,
                },
                Err(wanted) => Step::Read(wanted),
            },
            Exchange::UpgradesOnly(names_it) => Step::Answer {
                dispatched: Dispatched::Ready(ws::upgrade_required(*names_it)),
                set_by_cors: Vec::new(),
                routed: false,
            },
        }
    }
}

/// Serves until a shutdown signal (`Ok(None)`, after the shutdown hooks; the signal is
/// raised again) or until the process ends on its own: `Ok(Some(status))` at once, as
/// Node exits on an uncaught exception without closing anything
/// ([`crate::boot::ended`]).
async fn accept_loop(
    adapter: Arc<Adapter>,
    listeners: Vec<TcpListener>,
    mut shutdown: Option<Shutdown>,
    mut signals: Option<signal::Listener>,
    websockets: WebSockets,
) -> io::Result<Option<u8>> {
    let (closing, closed) = watch::channel(false);
    let mut connections = JoinSet::new();
    let mut door = Door::new();
    let mut hooks = None;
    let (received, container) = loop {
        tokio::select! {
            (stream, peer, main) = door.accept(&listeners) => {
                let (adapter, upgrades) = (Arc::clone(&adapter), websockets.shared.clone());
                let closed = closed.clone();
                connections.spawn(serve_connection(adapter, upgrades, stream, peer, main, closed));
            }
            // `NestApplicationContext.close(signal)`: the adapter's `beforeClose()`, then
            // `onModuleDestroy`, then `beforeApplicationShutdown`. The server goes on
            // meanwhile, new connections included.
            name = next_signal(&mut signals), if hooks.is_none() => {
                CLOSES.store(crate::releases::get().closes_on_shutdown, Ordering::Relaxed);
                let Some(Shutdown { container, .. }) = shutdown.take() else {
                    unreachable!("signals are only listened to with shutdown hooks");
                };
                hooks = Some(tokio::task::spawn_blocking(move || {
                    container.shutdown_hooks(ShutdownPhase::Destroy, Some(name));
                    container.shutdown_hooks(ShutdownPhase::BeforeShutdown, Some(name));
                    (name, container)
                }));
            }
            ran = finished(&mut hooks) => break ran.map_err(io::Error::other)?,
            status = crate::boot::ended() => return Ok(Some(status)),
            Some(_) = connections.join_next(), if !connections.is_empty() => {}
        }
    };
    // Then `dispose()` (the gateways' clients are cut off, the HTTP server stops listening
    // and waits for its connections) and `onApplicationShutdown`.
    let closing = Arc::new(closing);
    websockets.close(Arc::clone(&closing), listeners).await;
    if FORCE_CLOSE.load(Ordering::Relaxed) {
        connections.abort_all();
    } else {
        let _ = closing.send(true);
    }
    while connections.join_next().await.is_some() {}
    container.shutdown_hooks(ShutdownPhase::Shutdown, Some(received));
    signal::reraise(received)
}

/// One connection, until it is closed. `upgrades`: who gets it when a request asks for an
/// upgrade; without, such a request is like any other.
async fn serve_connection(
    adapter: Arc<Adapter>,
    upgrades: Option<Arc<ws::Endpoint>>,
    stream: TcpStream,
    peer: SocketAddr,
    main: bool,
    mut closed: watch::Receiver<bool>,
) {
    // `req.socket.remoteAddress`: Node writes an IPv4-mapped peer of a dual-stack socket as
    // `::ffff:a.b.c.d`, as Rust does.
    let remote = peer.ip().to_string();
    let title_case = adapter.title_case();
    let timed = !adapter.is_fastify();
    let talk = Arc::new(Talk::new());
    let hears = upgrades
        .as_ref()
        .is_some_and(|endpoint| endpoint.hears_upgrades());
    let stream = wire::Connection::new(stream, Arc::clone(&talk), title_case, hears);
    let mut service = service_fn({
        let (adapter, talk, remote) = (Arc::clone(&adapter), Arc::clone(&talk), remote.clone());
        let upgrades = upgrades.clone();
        move |request| {
            let (adapter, talk) = (Arc::clone(&adapter), Arc::clone(&talk));
            let upgrades = upgrades.clone();
            let remote = remote.clone();
            async move {
                talk.asked();
                let response =
                    respond(&adapter, upgrades.as_deref(), main, request, &talk, remote).await;
                if response.is_err() {
                    // Whoever refused it: Node's answer, and the end.
                    talk.refuse(400);
                }
                talk.answered();
                response
            }
        }
    });
    let mut http = http1::Builder::new();
    // hyper leaves the end of the client's side to `stream`.
    http.title_case_headers(title_case).half_close(true);
    let mut checks = tokio::time::interval(wire::CHECK_INTERVAL);
    let mut slow = None;
    let mut closing = false;
    let last_word = loop {
        let mut connection = http.serve_connection(TokioIo::new(stream.clone()), service);
        loop {
            // A broken connection only ends that connection, as in Node. Its end never
            // depends on hyper or the application: `watch()` asks the socket when they wait.
            let served = std::future::poll_fn(|cx| match Pin::new(&mut connection).poll(cx) {
                Poll::Ready(_) => Poll::Ready(()),
                Poll::Pending => stream.watch(cx),
            });
            tokio::select! {
                () = served => break,
                // Fastify sets `requestTimeout: 0`.
                _ = checks.tick(), if timed => {
                    if stream.timed_out(&mut slow) {
                        break;
                    }
                }
                _ = closed.changed(), if !closing => {
                    // `server.close()`: an idle connection closes now, a busy one after its
                    // last answer.
                    closing = true;
                    stream.close();
                }
            }
        }
        // Before hyper lets go of an answer whose head is out.
        let last_word = stream.last_word();
        let widens = stream.widen();
        let parts = connection.into_parts();
        if let Some(endpoint) = &upgrades
            && let Some(upgraded) = stream.upgraded()
        {
            return endpoint.upgrade(upgraded, remote).await;
        }
        if widens {
            http.max_headers(wire::MAX_HEADERS);
        } else if !stream.runs_on(&parts.read_buf).await {
            break last_word;
        }
        service = parts.service;
    };
    stream
        .finish(last_word.map(|status| adapter.last_word(main, status)))
        .await;
}

/// The gateways of an application whose ports are to be opened, or are open.
pub(crate) enum Gateways {
    Closed(ws::Setup),
    Open(WebSockets),
}

/// Opens the ports of the gateways' own, and serves them on the runtime.
pub(crate) fn open(setup: ws::Setup) -> io::Result<WebSockets> {
    crate::io::block_on(WebSockets::start(Some(Gateways::Closed(setup))))
}

/// The gateways of an application, and the ports they opened.
#[derive(Default)]
pub(crate) struct WebSockets {
    setup: ws::Setup,
    /// The gateways on the application's port.
    shared: Option<Arc<ws::Endpoint>>,
    ports: Vec<tokio::task::JoinHandle<()>>,
    /// `true` once the ports close.
    closing: Option<watch::Sender<bool>>,
}

impl WebSockets {
    async fn start(gateways: Option<Gateways>) -> io::Result<WebSockets> {
        let setup = match gateways {
            None => return Ok(WebSockets::default()),
            Some(Gateways::Open(open)) => return Ok(open),
            Some(Gateways::Closed(setup)) => setup,
        };
        let (closing, closed) = watch::channel(false);
        let ports = setup
            .listen()
            .await?
            .into_iter()
            .map(|own| tokio::spawn(serve_port(own, closed.clone())));
        Ok(WebSockets {
            ports: ports.collect(),
            shared: setup.shared.clone().map(Arc::new),
            setup,
            closing: Some(closing),
        })
    }

    /// Cuts the clients off, then closes the ports. `listeners` of the application's own
    /// port close with it, before that where Socket.IO shares it; `shared` tells its
    /// connections.
    async fn close(self, shared: Arc<watch::Sender<bool>>, listeners: Vec<TcpListener>) {
        #[cfg(feature = "socketio")]
        let listeners = match &self.setup.shared {
            Some(ws::Endpoint::SocketIo(_)) => {
                drop(listeners);
                Vec::new()
            }
            _ => listeners,
        };
        let own = self.closing.map(Arc::new);
        let stops = own.clone();
        let stops = move |application| {
            let closing = if application {
                Some(&shared)
            } else {
                stops.as_ref()
            };
            if let Some(closing) = closing {
                let _ = closing.send(true);
            }
        };
        self.setup.close(stops).await;
        drop(listeners);
        if let Some(closing) = own {
            let _ = closing.send(true);
        }
        for port in self.ports {
            let _ = port.await;
        }
    }
}

/// A port of a gateway's own, until `closed` says so and its connections are gone.
async fn serve_port(own: ws::Listening, closed: watch::Receiver<bool>) {
    let adapter = Arc::new(Adapter::UpgradesOnly {
        answers: own.endpoint.answers(),
    });
    let listeners = vec![own.listener];
    let mut connections = JoinSet::new();
    let mut door = Door::new();
    let mut closing = closed.clone();
    loop {
        tokio::select! {
            (stream, peer, main) = door.accept(&listeners) => {
                let (adapter, upgrades) = (Arc::clone(&adapter), Arc::clone(&own.endpoint));
                let closed = closed.clone();
                connections.spawn(serve_connection(
                    adapter, Some(upgrades), stream, peer, main, closed,
                ));
            }
            _ = closing.changed() => break,
            Some(_) = connections.join_next(), if !connections.is_empty() => {}
        }
    }
    drop(listeners);
    if own.endpoint.cuts_connections() {
        connections.abort_all();
    }
    while connections.join_next().await.is_some() {}
}

/// Listens to the signals of `enableShutdownHooks()`. They wait until [`accept_loop`] runs.
fn shutdown_signals(app: &App) -> io::Result<Option<signal::Listener>> {
    let shutdown = app.shutdown.as_ref();
    shutdown
        .map(|shutdown| signal::listen(&shutdown.signals))
        .transpose()
}

/// The next shutdown signal; never, without `enableShutdownHooks()`.
async fn next_signal(signals: &mut Option<signal::Listener>) -> &'static str {
    match signals {
        Some(listener) => listener.recv().await,
        None => std::future::pending().await,
    }
}

/// What the shutdown hooks' thread returns; never, before there is one.
async fn finished<T>(
    hooks: &mut Option<tokio::task::JoinHandle<T>>,
) -> Result<T, tokio::task::JoinError> {
    match hooks {
        Some(hooks) => hooks.await,
        None => std::future::pending().await,
    }
}

/// `app.listen(port)` binds every interface; prefer dual-stack IPv6 like Node.
/// `app.listen(port, host)` binds the host's address (the first one it resolves to).
/// Fastify binds other addresses ([`fastify::listen::bind`]).
async fn bind(app: &App, port: u16, host: Option<&str>) -> io::Result<Vec<TcpListener>> {
    if app.fastify.is_some() {
        if let Some(what) = unserved(app) {
            return Err(io::Error::other(format!(
                "the application on Fastify mounts {what}, which only Express runs here: it does not start without"
            )));
        }
        return fastify::listen::bind(port, host).await;
    }
    Ok(vec![listen(port, host).await?])
}

/// Node's `server.listen(port, host)`.
pub(crate) async fn listen(port: u16, host: Option<&str>) -> io::Result<TcpListener> {
    if let Some(host) = host {
        return TcpListener::bind((host, port)).await;
    }
    match TcpListener::bind(SocketAddr::from(([0u16; 8], port))).await {
        Ok(listener) => Ok(listener),
        Err(_) => TcpListener::bind(SocketAddr::from(([0u8; 4], port))).await,
    }
}

/// What an application on Fastify mounts that [`fastify::Service`] has no place for. The
/// build refuses these; one that gets past it must not answer as if they were not there.
fn unserved(app: &App) -> Option<&'static str> {
    if !app.layers.is_empty() {
        Some("a module's static files or pages")
    } else if app.cors.is_some() || app.stages.as_ref().is_some_and(|stages| !stages.is_empty()) {
        Some("middleware")
    } else {
        None
    }
}

/// Takes the listeners' connections. No failed `accept()` ends the process or keeps it
/// busy, as in Node (libuv's `uv__server_io()` and `uv__emfile_trick()`).
struct Door {
    /// A descriptor to give up when there are no others: with it a waiting connection can
    /// be taken, and closed. Otherwise it would wait, and the listener would report it, for
    /// as long as there are none.
    spare: Option<std::fs::File>,
    /// How many `accept()`s failed since the last one that did not.
    failed: u32,
}

impl Door {
    /// So many failures in a row are only clients that left again.
    const FAILURES: u32 = 256;
    const PAUSE: Duration = Duration::from_millis(10);

    fn new() -> Door {
        Door {
            spare: Door::spare(),
            failed: 0,
        }
    }

    fn spare() -> Option<std::fs::File> {
        std::fs::File::open("/").ok()
    }

    /// The next connection of any listener, and whether it is the first listener's.
    ///
    /// Nothing is lost when this is dropped while it waits.
    async fn accept(&mut self, listeners: &[TcpListener]) -> (TcpStream, SocketAddr, bool) {
        loop {
            let accepted = std::future::poll_fn(|cx| {
                for (index, listener) in listeners.iter().enumerate() {
                    if let Poll::Ready(accepted) = listener.poll_accept(cx) {
                        return Poll::Ready((accepted, index));
                    }
                }
                Poll::Pending
            });
            let (error, index) = match accepted.await {
                (Ok((stream, peer)), index) => {
                    self.failed = 0;
                    return (stream, peer, index == 0);
                }
                (Err(error), index) => (error, index),
            };
            self.failed += 1;
            // Usually only this connection failed: its client reset it before it was taken
            // (`ECONNABORTED`; on macOS it has no address then, or takes no options).
            let turned_away = no_descriptors(&error) && self.turn_away(&listeners[index]).await;
            // Whatever else fails may fail again at once.
            if !turned_away && (no_descriptors(&error) || self.failed >= Door::FAILURES) {
                tokio::time::sleep(Door::PAUSE).await;
            }
        }
    }

    /// Closes the connections that wait on `listener`, for want of descriptors to serve
    /// them; whether none waits any more.
    async fn turn_away(&mut self, listener: &TcpListener) -> bool {
        self.spare = None;
        let none_waits = std::future::poll_fn(|cx| {
            // Not without end: other connections are served meanwhile.
            for _ in 0..Door::FAILURES {
                match listener.poll_accept(cx) {
                    Poll::Pending => return Poll::Ready(true),
                    Poll::Ready(Err(error)) if no_descriptors(&error) => break,
                    Poll::Ready(_) => {}
                }
            }
            Poll::Ready(false)
        })
        .await;
        self.spare = Door::spare();
        none_waits && self.spare.is_some()
    }
}

/// `EMFILE` (the process has no more descriptors) or `ENFILE` (the system).
fn no_descriptors(error: &io::Error) -> bool {
    matches!(error.raw_os_error(), Some(23 | 24))
}

/// `NestApplication.getUrl()`'s host and port: `[::1]` for the IPv6 wildcard,
/// `127.0.0.1` for the IPv4 one, the bound address otherwise (in brackets for IPv6).
fn url_host(address: SocketAddr) -> String {
    let host = match address.ip() {
        IpAddr::V6(ip) if ip.is_unspecified() => "[::1]".to_owned(),
        IpAddr::V6(ip) => format!("[{ip}]"),
        IpAddr::V4(ip) if ip.is_unspecified() => "127.0.0.1".to_owned(),
        IpAddr::V4(ip) => ip.to_string(),
    };
    format!("{host}:{}", address.port())
}

async fn respond(
    adapter: &Adapter,
    upgrades: Option<&ws::Endpoint>,
    main: bool,
    request: Request<Incoming>,
    talk: &Arc<Talk>,
    remote: String,
) -> Result<Response<Body>, Broken> {
    let (parts, incoming) = request.into_parts();
    let http_1_0 = parts.version == hyper::Version::HTTP_10;
    if http_1_0 {
        talk.change(Change::Version);
    }
    if !http_1_0 && !parts.headers.contains_key(hyper::header::HOST) {
        return Ok(without_body(400, true));
    }
    let mut payload = Payload::new(incoming, talk);
    // `Expect`, before the application sees the request.
    if !http_1_0 && parts.headers.contains_key(hyper::header::EXPECT) {
        if !expects_continue(&parts) {
            if let Some(rest) = payload {
                drop_rest(rest, closes(&parts, &[]));
            }
            return Ok(without_body(417, closes(&parts, &[])));
        }
        match &mut payload {
            Some(payload) => payload.expected().await,
            None => talk.change(Change::Continue),
        }
    }
    if matches!(adapter, Adapter::UpgradesOnly { answers: None }) {
        talk.park(true);
        return std::future::pending().await;
    }
    let mut head = request_head(&parts);
    head.remote_address = Some(remote);
    #[cfg(feature = "socketio")]
    if let Some(servers) = upgrades.and_then(ws::Endpoint::socketio) {
        if let Some(taken) = servers.takes(&head) {
            let answer = crate::socketio::respond(taken, head, &mut payload, talk).await?;
            return Ok(socketio_response(&parts, answer, payload, talk));
        }
        if matches!(adapter, Adapter::UpgradesOnly { .. }) {
            // The server socket.io makes for a port of its own.
            if let Some(rest) = payload {
                drop_rest(rest, closes(&parts, &[]));
            }
            return Ok(without_body(404, false));
        }
    }
    #[cfg(not(feature = "socketio"))]
    let _ = upgrades;
    let unread = payload.map(Unread::new);
    let mut exchange = adapter.exchange(&head, unread.clone());
    let mut read = None;
    let mut waited = false;
    let (dispatched, set_by_cors, routed) = loop {
        match exchange.run(read.take()) {
            Step::Answer {
                dispatched,
                set_by_cors,
                routed,
            } => break (dispatched, set_by_cors, routed),
            Step::Read(wanted) => {
                let payload = unread.as_ref().and_then(Unread::take);
                read = Some(match payload {
                    None => Read::Whole(Bytes::new()),
                    Some(mut payload) => payload.read(wanted).await?,
                });
                waited = true;
            }
        }
    };
    drop(exchange);
    // Node's parser is past the body before its reader gets it.
    if waited && talk.refused() {
        return Err(Broken);
    }
    if talk.refused_early() {
        // Bytes Node refuses right behind the head: it comes to them before the microtask
        // in which a route answers, but after what the framework answers at once. Without
        // Fastify's own handler Node then sees an answer and adds nothing.
        if routed {
            return Err(Broken);
        }
        talk.silence(!main || !adapter.is_fastify());
    }
    let parked = !matches!(dispatched, Dispatched::Ready(_));
    let (mut outgoing, body) = match dispatched {
        Dispatched::Ready(outgoing) => (outgoing, None),
        // The handler waits for a timer; the realm is free meanwhile.
        Dispatched::Pending(reply) => {
            talk.park(true);
            let outgoing = reply
                .await
                .expect("the timer that settles a handler's promise sends its reply");
            talk.park(false);
            (outgoing, None)
        }
        // An event stream: its head once Nest writes it, then its chunks as they come.
        Dispatched::Stream(reply) => {
            talk.park(true);
            let streamed = reply
                .await
                .expect("an event stream sends its head or an error reply");
            talk.park(false);
            let body = match (streamed.body, streamed.head) {
                (Some(chunks), _) => Some(Body::Stream {
                    chunks,
                    streaming: Streaming::start(Arc::clone(talk)),
                }),
                (None, true) => Some(Body::Head),
                (None, false) => None,
            };
            (streamed.outgoing, body)
        }
    };
    if !set_by_cors.is_empty() {
        cors::merge(set_by_cors, &mut outgoing);
    }
    let rest = unread.as_ref().and_then(Unread::take);
    // An event stream's own `Connection: keep-alive` stays. So does an answer that was
    // ready while the one in front of it ran: it had no socket yet by which ExpressAdapter
    // tells that the server closes.
    if CLOSES.load(Ordering::Relaxed)
        && !matches!(adapter, Adapter::UpgradesOnly { .. })
        && !closes(&parts, &[])
        && !has_connection(&outgoing.headers)
        && (parked || !talk.queued())
        && !talk.is_gone()
    {
        outgoing
            .headers
            .push(("Connection".to_owned(), "close".to_owned()));
        if rest.is_none() {
            talk.close_after();
        }
    }
    // Node reads and drops what is left of a body before the connection's next request;
    // a connection that closes after this answer closes without.
    let last = closes(&parts, &outgoing.headers);
    if let Some(rest) = rest {
        drop_rest(rest, last);
    }
    if http_1_0 && last && !has_connection(&outgoing.headers) {
        outgoing
            .headers
            .push(("Connection".to_owned(), "close".to_owned()));
    }
    let mut response = response(outgoing, talk);
    if http_1_0 && last {
        // Else hyper adds a `keep-alive` the client asked for to our `close`.
        *response.version_mut() = hyper::Version::HTTP_10;
    }
    if let Some(body) = body {
        *response.body_mut() = body;
    }
    Ok(response)
}

/// What a Socket.IO server answered, as Node writes it.
#[cfg(feature = "socketio")]
fn socketio_response(
    parts: &hyper::http::request::Parts,
    answer: crate::socketio::Answer,
    rest: Option<Payload>,
    talk: &Arc<Talk>,
) -> Response<Body> {
    let crate::socketio::Answer {
        status,
        mut headers,
        body,
        chunked,
        cut,
    } = answer;
    for (name, _) in &headers {
        if let Some(change) = Change::of_name(name) {
            talk.change(change);
        }
    }
    let last = closes(parts, &[]);
    if cut {
        // The rest of the body is not waited for.
        talk.cut();
    } else if let Some(rest) = rest {
        drop_rest(rest, last);
    }
    let http_1_0 = parts.version == hyper::Version::HTTP_10;
    // Node ends a body whose length it does not say with the connection, for HTTP/1.0.
    let ends = last || http_1_0 && chunked && !matches!(status, 204 | 304);
    if ends {
        // hyper's own would come behind.
        let date = crate::js::date::utc_string(crate::js::date::now());
        headers.push(("Date".to_owned(), date));
        headers.push(("Connection".to_owned(), "close".to_owned()));
    }
    let outgoing = crate::express::Outgoing {
        status,
        headers,
        body: Vec::new(),
    };
    let mut response = response(outgoing, talk);
    if http_1_0 && ends {
        *response.version_mut() = hyper::Version::HTTP_10;
    }
    *response.body_mut() = if chunked {
        Body::Chunk(Some(body))
    } else {
        Body::Full(Full::new(body))
    };
    response
}

/// A response's body: all of it at once, or an event stream's chunks as they are
/// written (each one chunk of the chunked encoding, as Node writes them); a HEAD
/// response of an event stream has none, and no length.
pub(crate) enum Body {
    Full(Full<Bytes>),
    Stream {
        chunks: tokio::sync::mpsc::UnboundedReceiver<Bytes>,
        streaming: Streaming,
    },
    Head,
    /// Nothing, in the chunked encoding.
    Empty,
    /// All of it at once, in the chunked encoding.
    #[cfg(feature = "socketio")]
    Chunk(Option<Bytes>),
}

/// While a response's body streams: Node's answer to refused bytes cannot follow, and the
/// stream ends when the client is gone.
pub(crate) struct Streaming(Arc<Talk>);

impl Streaming {
    fn start(talk: Arc<Talk>) -> Streaming {
        talk.stream(true);
        Streaming(talk)
    }
}

impl Drop for Streaming {
    fn drop(&mut self) {
        self.0.stream(false);
    }
}

fn drop_rest(mut rest: Payload, closes: bool) {
    if !closes {
        tokio::spawn(async move { rest.drop_rest().await });
    }
}

fn has_connection(headers: &[(String, String)]) -> bool {
    headers
        .iter()
        .any(|(name, _)| name.eq_ignore_ascii_case("connection"))
}

/// Node's `continueExpression`, `/(?:^|\W)100-continue(?:$|\W)/i`, over the joined values.
fn expects_continue(request: &hyper::http::request::Parts) -> bool {
    const EXPECTED: &[u8] = b"100-continue";
    let word = |byte: Option<&u8>| byte.is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'_');
    request
        .headers
        .get_all(hyper::header::EXPECT)
        .iter()
        .any(|value| {
            let value = value.as_bytes();
            value
                .windows(EXPECTED.len())
                .enumerate()
                .any(|(at, window)| {
                    window.eq_ignore_ascii_case(EXPECTED)
                        && !word(at.checked_sub(1).and_then(|at| value.get(at)))
                        && !word(value.get(at + EXPECTED.len()))
                })
        })
}

/// What Node's HTTP server answers itself, `res.writeHead(status); res.end()`: chunked,
/// and empty.
fn without_body(status: u16, close: bool) -> Response<Body> {
    let mut response = Response::builder().status(status);
    if close {
        response = response.header(hyper::header::CONNECTION, "close");
    }
    response
        .body(Body::Empty)
        .expect("a status and one header are valid")
}

/// Node's `http.STATUS_CODES` where hyper writes another reason phrase, or none.
fn reason(status: hyper::StatusCode) -> Option<&'static str> {
    match status.as_u16() {
        203 => Some("Non-Authoritative Information"),
        418 => Some("I'm a Teapot"),
        509 => Some("Bandwidth Limit Exceeded"),
        _ if status.canonical_reason().is_none() => Some("unknown"),
        _ => None,
    }
}

/// Whether the connection ends with this answer: `Connection: close` of either side, or
/// HTTP/1.0 without `Connection: keep-alive`.
fn closes(request: &hyper::http::request::Parts, answer: &[(String, String)]) -> bool {
    let has = |value: &str, token: &str| {
        value
            .split(',')
            .any(|part| part.trim().eq_ignore_ascii_case(token))
    };
    let mut asked = request
        .headers
        .get_all(hyper::header::CONNECTION)
        .iter()
        .filter_map(|value| value.to_str().ok());
    let of_request = if request.version == hyper::Version::HTTP_10 {
        !asked.any(|value| has(value, "keep-alive"))
    } else {
        asked.any(|value| has(value, "close"))
    };
    of_request
        || answer
            .iter()
            .any(|(name, value)| name.eq_ignore_ascii_case("connection") && has(value, "close"))
}

impl hyper::body::Body for Body {
    type Data = Bytes;
    type Error = Infallible;

    fn poll_frame(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<hyper::body::Frame<Bytes>, Infallible>>> {
        match self.get_mut() {
            Body::Full(full) => Pin::new(full).poll_frame(cx),
            Body::Stream { streaming, .. } if streaming.0.is_gone() => Poll::Ready(None),
            Body::Stream { chunks, .. } => chunks
                .poll_recv(cx)
                .map(|chunk| chunk.map(|bytes| Ok(hyper::body::Frame::data(bytes)))),
            Body::Head | Body::Empty => Poll::Ready(None),
            #[cfg(feature = "socketio")]
            Body::Chunk(chunk) => {
                let chunk = chunk.take().filter(|chunk| !chunk.is_empty());
                Poll::Ready(chunk.map(|chunk| Ok(hyper::body::Frame::data(chunk))))
            }
        }
    }

    fn is_end_stream(&self) -> bool {
        match self {
            Body::Full(full) => full.is_end_stream(),
            Body::Stream { .. } | Body::Empty => false,
            Body::Head => true,
            #[cfg(feature = "socketio")]
            Body::Chunk(_) => false,
        }
    }

    fn size_hint(&self) -> hyper::body::SizeHint {
        match self {
            Body::Full(full) => full.size_hint(),
            Body::Stream { .. } | Body::Head | Body::Empty => hyper::body::SizeHint::default(),
            #[cfg(feature = "socketio")]
            Body::Chunk(_) => hyper::body::SizeHint::default(),
        }
    }
}

fn response(outgoing: crate::express::Outgoing, talk: &Talk) -> Response<Body> {
    let mut response = Response::builder().status(outgoing.status);
    // hyper never sends `Content-Length` with a 204 or a 304; Node sends the one set
    // (`Content-Length: 0` of an answered CORS preflight). A marker header of the same
    // length goes out in its place, and the connection's writer renames it.
    let no_length = matches!(outgoing.status, 204 | 304);
    for (name, value) in &outgoing.headers {
        let name = if no_length && name.eq_ignore_ascii_case("content-length") {
            talk.change(Change::Length);
            LENGTH_MARKER
        } else {
            name.as_str()
        };
        response = response.header(name, header_value(value));
    }
    let mut response = response
        .body(Body::Full(Full::new(Bytes::from(outgoing.body))))
        .expect("status and headers come from the dispatcher and are valid");
    if let Some(reason) = reason(response.status()) {
        response
            .extensions_mut()
            .insert(ReasonPhrase::from_static(reason.as_bytes()));
    }
    response
}

/// Node writes a value as Latin-1; one that has more was refused by whoever set it.
fn header_value(value: &str) -> hyper::http::HeaderValue {
    use hyper::http::HeaderValue;
    HeaderValue::from_str(value).unwrap_or_else(|_| {
        let bytes = value.chars().map(|char| char as u32 as u8);
        let bytes = bytes.collect::<Vec<_>>();
        HeaderValue::from_bytes(&bytes).expect("headers come from the dispatcher and are valid")
    })
}

fn request_head(parts: &hyper::http::request::Parts) -> RequestHead {
    RequestHead {
        method: parts.method.as_str().to_owned(),
        // An absolute-form target with an empty path (`http://h?a=1`) has a path-and-query
        // that starts with `?`; Node's parseurl reads its pathname as `/`, so the path
        // the app routes on gets that `/` back.
        original_url: parts.uri.path_and_query().map_or_else(
            || "/".to_owned(),
            |pq| match pq.as_str() {
                query if query.starts_with('?') => format!("/{query}"),
                path_and_query => path_and_query.to_owned(),
            },
        ),
        // Node reads header values as Latin-1, one character per byte.
        headers: parts
            .headers
            .iter()
            .map(|(name, value)| {
                (
                    name.as_str().to_owned(),
                    JsString::from_latin1(value.as_bytes()),
                )
            })
            .collect(),
        remote_address: None,
        absolute: parts
            .uri
            .scheme_str()
            .zip(parts.uri.authority())
            .map(|(scheme, authority)| (scheme.to_owned(), authority.as_str().to_owned())),
    }
}

#[cfg(test)]
mod tests {
    use super::bind;
    use crate::{App, app::Port, dispatch, fastify, middleware};

    #[test]
    fn a_header_value_goes_out_as_latin1() {
        assert_eq!(super::header_value("a b").as_bytes(), b"a b");
        // `enableCors({ origin: true })` gives back what the client sent.
        assert_eq!(super::header_value("http://é").as_bytes(), b"http://\xe9");
    }

    struct Nothing;

    impl middleware::Layer for Nothing {}

    #[test]
    fn fastify_does_not_start_without_what_only_express_runs() {
        let app = || {
            App::new(Port::fixed(0)).fastify(Some(fastify::Setup::new(fastify::Options {
                strict_media_type: false,
            })))
        };
        let started = |app: App| {
            crate::io::block_on(bind(&app, 0, Some("127.0.0.1")))
                .map(|_| ())
                .map_err(|error| error.to_string())
        };
        assert_eq!(started(app()), Ok(()));
        assert_eq!(
            started(app().layers(vec![Box::new(Nothing)])),
            Err("the application on Fastify mounts a module's static files or pages, which only Express runs here: it does not start without".to_owned())
        );
        assert_eq!(
            started(app().stages(dispatch::default_stages(None))),
            Err("the application on Fastify mounts middleware, which only Express runs here: it does not start without".to_owned())
        );
    }
}
