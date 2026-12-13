//! The HTTP/1.1 listener (hyper on a multi-threaded tokio runtime).

use std::{convert::Infallible, io, net::SocketAddr, sync::Arc};

use bytes::Bytes;
use http_body_util::{BodyExt, Full};
use hyper::{Request, Response, body::Incoming, server::conn::http1, service::service_fn};
use hyper_util::rt::TokioIo;
use tokio::net::TcpListener;

use tokio::{sync::watch, task::JoinSet};

use crate::{
    App, Route,
    app::{Listening, Shutdown},
    di::ShutdownPhase,
    dispatch::{self, Dispatched, NotFound},
    exception::Thrown,
    express::RequestHead,
    js::JsString,
    middleware::Layer,
    signal,
};

pub(crate) fn serve(app: App, port: u16) -> io::Result<()> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    runtime.block_on(accept_loop(
        Arc::new((app.routes, app.layers, app.not_found)),
        port,
        app.listening,
        app.shutdown,
    ))
}

type Routes = (Vec<Route>, Vec<Box<dyn Layer>>, NotFound);

async fn accept_loop(
    routes: Arc<Routes>,
    port: u16,
    listening: Option<Listening>,
    shutdown: Option<Shutdown>,
) -> io::Result<()> {
    let listener = bind(port).await?;
    eprintln!("nest-ultrafast: listening on port {port}");
    if let Some(listening) = listening {
        // `NestApplication.getUrl()`: `[::1]` for the IPv6 wildcard, `127.0.0.1` for
        // the IPv4 one.
        let address = listener.local_addr()?;
        let host = if address.is_ipv6() {
            "[::1]"
        } else {
            "127.0.0.1"
        };
        let url = format!("http://{host}:{}", address.port());
        let _realm = crate::realm::enter();
        let outcome = listening(&url);
        crate::js::run_microtasks();
        if let Err(thrown) = outcome {
            // The promise of `bootstrap()` rejects and nothing handles it: Node prints
            // the error and exits with status 1.
            match &thrown {
                Thrown::Error(error) => eprintln!("nest-ultrafast: bootstrap() threw {error}"),
                other => eprintln!("nest-ultrafast: bootstrap() threw {}", other.describe()),
            }
            std::process::exit(1);
        }
    }
    let mut signals = match &shutdown {
        Some(shutdown) => Some(signal::listen(&shutdown.signals)?),
        None => None,
    };
    let (closing, closed) = watch::channel(false);
    let mut connections = JoinSet::new();
    let received = loop {
        tokio::select! {
            accepted = listener.accept() => {
                let (stream, _) = accepted?;
                let routes = Arc::clone(&routes);
                let mut closed = closed.clone();
                connections.spawn(async move {
                    let service = service_fn(move |request| {
                        let routes = Arc::clone(&routes);
                        async move { Ok::<_, Infallible>(respond(&routes, request).await) }
                    });
                    // A broken connection only ends that connection, as in Node.
                    let connection = http1::Builder::new()
                        .title_case_headers(true)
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
            Some(_) = connections.join_next(), if !connections.is_empty() => {}
        }
    };
    let Some(Shutdown { container, .. }) = shutdown else {
        unreachable!("signals are only listened to with shutdown hooks");
    };
    // `NestApplicationContext.close(signal)`: `onModuleDestroy`, then
    // `beforeApplicationShutdown`, then `dispose()` (the HTTP server stops listening and
    // waits for its connections), then `onApplicationShutdown`.
    container.shutdown_hooks(ShutdownPhase::Destroy, received);
    container.shutdown_hooks(ShutdownPhase::BeforeShutdown, received);
    drop(listener);
    let _ = closing.send(true);
    while connections.join_next().await.is_some() {}
    container.shutdown_hooks(ShutdownPhase::Shutdown, received);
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
async fn bind(port: u16) -> io::Result<TcpListener> {
    match TcpListener::bind(SocketAddr::from(([0u16; 8], port))).await {
        Ok(listener) => Ok(listener),
        Err(_) => TcpListener::bind(SocketAddr::from(([0u8; 4], port))).await,
    }
}

async fn respond(routes: &Routes, request: Request<Incoming>) -> Response<Full<Bytes>> {
    let (parts, incoming) = request.into_parts();
    let head = request_head(&parts);
    // The body parsers read the whole body; a body that breaks off is treated as empty.
    let body = match incoming.collect().await {
        Ok(collected) => collected.to_bytes(),
        Err(_) => Bytes::new(),
    };
    let outgoing = match dispatch::start(&routes.0, &routes.1, &routes.2, &head, &body) {
        Dispatched::Ready(outgoing) => outgoing,
        // The handler waits for a timer; the realm is free meanwhile.
        Dispatched::Pending(reply) => reply
            .await
            .expect("the timer that settles a handler's promise sends its reply"),
    };
    let mut response = Response::builder().status(outgoing.status);
    for (name, value) in &outgoing.headers {
        response = response.header(name.as_str(), value.as_str());
    }
    response
        .body(Full::new(Bytes::from(outgoing.body)))
        .expect("status and headers come from the dispatcher and are valid")
}

fn request_head(parts: &hyper::http::request::Parts) -> RequestHead {
    RequestHead {
        method: parts.method.as_str().to_owned(),
        original_url: parts
            .uri
            .path_and_query()
            .map_or_else(|| "/".to_owned(), |pq| pq.as_str().to_owned()),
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
    }
}
