//! The HTTP/1.1 listener (hyper on a multi-threaded tokio runtime).

use std::{
    convert::Infallible,
    io,
    net::{IpAddr, SocketAddr},
    pin::Pin,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    task::{Context, Poll, ready},
};

use bytes::Bytes;
use http_body_util::{BodyExt, Full};
use hyper::{Request, Response, body::Incoming, server::conn::http1, service::service_fn};
use hyper_util::rt::TokioIo;
use tokio::{
    io::{AsyncRead, AsyncWrite, ReadBuf},
    net::{TcpListener, TcpStream},
};

use tokio::{sync::watch, task::JoinSet};

use crate::{
    App, Route,
    app::{Shutdown, StartFailure},
    cors,
    di::ShutdownPhase,
    dispatch::{self, Dispatched, NotFound, Stage},
    express::RequestHead,
    fastify,
    js::JsString,
    middleware::Layer,
    signal,
};

/// Listens and serves until the process is stopped (`Ok(None)`), or, when the code after
/// `app.listen()` failed, `Ok(Some(status))`: the status the process ends with.
pub(crate) fn serve(app: App, port: u16, host: Option<String>) -> io::Result<Option<u8>> {
    // A timer callback's uncaught exception ended the process while it started.
    if let Some(status) = crate::boot::exiting() {
        return Ok(Some(status));
    }
    crate::io::runtime().block_on(async move {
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
        accept_loop(Arc::new(adapter), listeners, app.shutdown).await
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

/// The server a bootstrap run as application code started (`app.listen()`), until the
/// process ends.
static SERVED: std::sync::Mutex<Option<tokio::task::JoinHandle<io::Result<Option<u8>>>>> =
    std::sync::Mutex::new(None);

/// `server.listen(port, host)` from `app.listen()` in bootstrap code: binds, then serves
/// on the runtime while that code goes on. The URL `app.getUrl()` resolves to.
pub(crate) fn start(app: App, port: u16, host: Option<String>) -> io::Result<String> {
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
    let task = crate::io::runtime().spawn(accept_loop(Arc::new(adapter), listeners, app.shutdown));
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

    /// The reply, and the headers the `cors` middleware adds to it.
    fn start(&self, head: &RequestHead, body: &Bytes) -> (Dispatched, Vec<(String, String)>) {
        match self {
            Adapter::Express {
                routes,
                layers,
                not_found,
                stages,
            } => dispatch::start(routes, layers, not_found, stages, head, body),
            Adapter::Fastify(service) => (service.start(head, body), Vec::new()),
        }
    }

    /// The answer to a request that Node's HTTP parser refuses: Node's own, which Express
    /// leaves as it is (`Content-Length: 0` is hyper's), or Fastify's `clientErrorHandler`.
    /// Fastify sets that on its main server only, not on those of `localhost`'s other
    /// addresses.
    fn client_error(&self, main: bool) -> crate::express::Outgoing {
        let mut headers = vec![("connection".to_owned(), "close".to_owned())];
        let mut body = Vec::new();
        if main && matches!(self, Adapter::Fastify(_)) {
            headers.push(("content-type".to_owned(), "application/json".to_owned()));
            body = br#"{"error":"Bad Request","message":"Client Error","statusCode":400}"#.to_vec();
        }
        crate::express::Outgoing {
            status: 400,
            headers,
            body,
        }
    }

    /// Express writes header names as they are set (`Content-Type`), Fastify lower-cased.
    fn title_case(&self) -> bool {
        matches!(self, Adapter::Express { .. })
    }
}

/// Serves until a shutdown signal (`Ok(None)`, after the shutdown hooks; the signal is
/// raised again) or until the process ends on its own: `Ok(Some(status))` at once, as
/// Node exits on an uncaught exception without closing anything
/// ([`crate::boot::ended`]).
async fn accept_loop(
    adapter: Arc<Adapter>,
    listeners: Vec<TcpListener>,
    shutdown: Option<Shutdown>,
) -> io::Result<Option<u8>> {
    let mut signals = match &shutdown {
        Some(shutdown) => Some(signal::listen(&shutdown.signals)?),
        None => None,
    };
    let (closing, closed) = watch::channel(false);
    let mut connections = JoinSet::new();
    let received = loop {
        tokio::select! {
            accepted = accept(&listeners) => {
                let (stream, peer, main) = accepted?;
                // `req.socket.remoteAddress`: Node writes an IPv4-mapped peer of a
                // dual-stack socket as `::ffff:a.b.c.d`, as Rust does.
                let remote = peer.ip().to_string();
                let adapter = Arc::clone(&adapter);
                let title_case = adapter.title_case();
                let mut closed = closed.clone();
                connections.spawn(async move {
                    let armed = Arc::new(AtomicBool::new(false));
                    let stream = ZeroLength::new(stream, Arc::clone(&armed), title_case);
                    let service = service_fn(move |request| {
                        let adapter = Arc::clone(&adapter);
                        let armed = Arc::clone(&armed);
                        let remote = remote.clone();
                        async move {
                            Ok::<_, Infallible>(respond(&adapter, request, &armed, remote, main).await)
                        }
                    });
                    // A broken connection only ends that connection, as in Node.
                    let connection = http1::Builder::new()
                        .title_case_headers(title_case)
                        .serve_connection(TokioIo::new(stream), service);
                    tokio::pin!(connection);
                    tokio::select! {
                        _ = connection.as_mut() => {}
                        _ = closed.changed() => {
                            // `server.close()`: an idle connection closes now, a busy one
                            // after its response.
                            connection.as_mut().graceful_shutdown();
                            let _ = connection.await;
                        }
                    }
                });
            }
            name = next_signal(&mut signals) => break name,
            status = crate::boot::ended() => return Ok(Some(status)),
            Some(_) = connections.join_next(), if !connections.is_empty() => {}
        }
    };
    let Some(Shutdown { container, .. }) = shutdown else {
        unreachable!("signals are only listened to with shutdown hooks");
    };
    // `NestApplicationContext.close(signal)`: `onModuleDestroy`, then
    // `beforeApplicationShutdown`, then `dispose()` (the HTTP server stops listening and
    // waits for its connections), then `onApplicationShutdown`.
    container.shutdown_hooks(ShutdownPhase::Destroy, Some(received));
    container.shutdown_hooks(ShutdownPhase::BeforeShutdown, Some(received));
    drop(listeners);
    if FORCE_CLOSE.load(Ordering::Relaxed) {
        connections.abort_all();
    } else {
        let _ = closing.send(true);
    }
    while connections.join_next().await.is_some() {}
    container.shutdown_hooks(ShutdownPhase::Shutdown, Some(received));
    signal::reraise(received)
}

/// The next shutdown signal; never, without `enableShutdownHooks()`.
async fn next_signal(signals: &mut Option<signal::Listener>) -> &'static str {
    match signals {
        Some(listener) => listener.recv().await,
        None => std::future::pending().await,
    }
}

/// `app.listen(port)` binds every interface; prefer dual-stack IPv6 like Node.
/// `app.listen(port, host)` binds the host's address (the first one it resolves to).
/// Fastify binds other addresses ([`fastify::listen::bind`]).
async fn bind(app: &App, port: u16, host: Option<&str>) -> io::Result<Vec<TcpListener>> {
    if app.fastify.is_some() {
        return fastify::listen::bind(port, host).await;
    }
    if let Some(host) = host {
        return Ok(vec![TcpListener::bind((host, port)).await?]);
    }
    let listener = match TcpListener::bind(SocketAddr::from(([0u16; 8], port))).await {
        Ok(listener) => listener,
        Err(_) => TcpListener::bind(SocketAddr::from(([0u8; 4], port))).await?,
    };
    Ok(vec![listener])
}

/// The next connection of any listener, and whether it is the first listener's.
async fn accept(listeners: &[TcpListener]) -> io::Result<(TcpStream, SocketAddr, bool)> {
    std::future::poll_fn(|cx| {
        for (index, listener) in listeners.iter().enumerate() {
            if let Poll::Ready(accepted) = listener.poll_accept(cx) {
                return Poll::Ready(accepted.map(|(stream, peer)| (stream, peer, index == 0)));
            }
        }
        Poll::Pending
    })
    .await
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
    request: Request<Incoming>,
    armed: &AtomicBool,
    remote: String,
    main: bool,
) -> Response<Body> {
    let (parts, incoming) = request.into_parts();
    // hyper takes raw UTF-8 in a target, Node's parser no byte above 0x7F.
    if parts
        .uri
        .path_and_query()
        .is_some_and(|target| !target.as_str().is_ascii())
    {
        return response(adapter.client_error(main), armed);
    }
    let mut head = request_head(&parts);
    head.remote_address = Some(remote);
    // The body parsers read the whole body; a body that breaks off is treated as empty.
    let body = match incoming.collect().await {
        Ok(collected) => collected.to_bytes(),
        Err(_) => Bytes::new(),
    };
    let (dispatched, set_by_cors) = adapter.start(&head, &body);
    let (mut outgoing, body) = match dispatched {
        Dispatched::Ready(outgoing) => (outgoing, None),
        // The handler waits for a timer; the realm is free meanwhile.
        Dispatched::Pending(reply) => (
            reply
                .await
                .expect("the timer that settles a handler's promise sends its reply"),
            None,
        ),
        // An event stream: its head once Nest writes it, then its chunks as they come.
        Dispatched::Stream(reply) => {
            let streamed = reply
                .await
                .expect("an event stream sends its head or an error reply");
            let body = match (streamed.body, streamed.head) {
                (Some(receiver), _) => Some(Body::Stream(receiver)),
                (None, true) => Some(Body::Head),
                (None, false) => None,
            };
            (streamed.outgoing, body)
        }
    };
    if !set_by_cors.is_empty() {
        cors::merge(set_by_cors, &mut outgoing);
    }
    let mut response = response(outgoing, armed);
    if let Some(body) = body {
        *response.body_mut() = body;
    }
    response
}

/// A response's body: all of it at once, or an event stream's chunks as they are
/// written (each one chunk of the chunked encoding, as Node writes them); a HEAD
/// response of an event stream has none, and no length.
pub(crate) enum Body {
    Full(Full<Bytes>),
    Stream(tokio::sync::mpsc::UnboundedReceiver<Bytes>),
    Head,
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
            Body::Stream(receiver) => receiver
                .poll_recv(cx)
                .map(|chunk| chunk.map(|bytes| Ok(hyper::body::Frame::data(bytes)))),
            Body::Head => Poll::Ready(None),
        }
    }

    fn is_end_stream(&self) -> bool {
        match self {
            Body::Full(full) => full.is_end_stream(),
            Body::Stream(_) => false,
            Body::Head => true,
        }
    }

    fn size_hint(&self) -> hyper::body::SizeHint {
        match self {
            Body::Full(full) => full.size_hint(),
            Body::Stream(_) | Body::Head => hyper::body::SizeHint::default(),
        }
    }
}

fn response(outgoing: crate::express::Outgoing, armed: &AtomicBool) -> Response<Body> {
    let mut response = Response::builder().status(outgoing.status);
    // hyper never sends `Content-Length` with a 204 or a 304; Node sends the one set
    // (`Content-Length: 0` of an answered CORS preflight). A marker header of the same
    // length goes out in its place, and the connection's writer renames it.
    let no_length = matches!(outgoing.status, 204 | 304);
    for (name, value) in &outgoing.headers {
        let name = if no_length && name.eq_ignore_ascii_case("content-length") {
            armed.store(true, Ordering::Relaxed);
            LENGTH_MARKER
        } else {
            name.as_str()
        };
        response = response.header(name, value.as_str());
    }
    response
        .body(Body::Full(Full::new(Bytes::from(outgoing.body))))
        .expect("status and headers come from the dispatcher and are valid")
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

/// The header that stands for `Content-Length` on a 204 or 304 response, as long as
/// `Content-Length`, so renaming it changes no length; and both names as hyper writes
/// them, in title case (Express) or lower case (Fastify).
const LENGTH_MARKER: &str = "x-nu-zero-len0";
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

/// The connection's stream, which writes [`LENGTH_MARKER`] as `Content-Length`. It only
/// looks at what it writes while a response with the marker is on its way (`armed`).
struct ZeroLength<S> {
    inner: S,
    armed: Arc<AtomicBool>,
    written: &'static Written,
    /// How much of the renamed header a partial write already sent.
    sent: usize,
}

impl<S> ZeroLength<S> {
    fn new(inner: S, armed: Arc<AtomicBool>, title_case: bool) -> Self {
        ZeroLength {
            inner,
            armed,
            written: if title_case { &TITLE_CASE } else { &LOWER_CASE },
            sent: 0,
        }
    }
}

impl<S: AsyncRead + Unpin> AsyncRead for ZeroLength<S> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_read(cx, buf)
    }
}

impl<S: AsyncWrite + Unpin> AsyncWrite for ZeroLength<S> {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        let this = &mut *self;
        if !this.armed.load(Ordering::Relaxed) {
            return Pin::new(&mut this.inner).poll_write(cx, buf);
        }
        // The rest of a renamed header a partial write cut.
        if this.sent > 0 {
            let rest = &this.written.length[this.sent..];
            let n = ready!(Pin::new(&mut this.inner).poll_write(cx, rest))?;
            this.finish(n);
            return Poll::Ready(Ok(n));
        }
        match buf
            .windows(this.written.marker.len())
            .position(|window| window == this.written.marker)
        {
            // Up to the marker first, so that it starts a write of its own.
            Some(at) if at > 0 => Pin::new(&mut this.inner).poll_write(cx, &buf[..at]),
            Some(_) => {
                let n = ready!(Pin::new(&mut this.inner).poll_write(cx, this.written.length))?;
                this.finish(n);
                Poll::Ready(Ok(n))
            }
            None => Pin::new(&mut this.inner).poll_write(cx, buf),
        }
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_shutdown(cx)
    }
}

impl<S> ZeroLength<S> {
    /// `n` more bytes of the renamed header are written; once all are, the writer stops
    /// looking.
    fn finish(&mut self, n: usize) {
        self.sent += n;
        if self.sent >= self.written.length.len() {
            self.sent = 0;
            self.armed.store(false, Ordering::Relaxed);
        }
    }
}
