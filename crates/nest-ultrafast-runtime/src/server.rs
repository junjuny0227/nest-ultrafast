//! The HTTP/1.1 listener (hyper on a multi-threaded tokio runtime).

use std::{convert::Infallible, io, net::SocketAddr, sync::Arc};

use bytes::Bytes;
use http_body_util::{BodyExt, Full};
use hyper::{Request, Response, body::Incoming, server::conn::http1, service::service_fn};
use hyper_util::rt::TokioIo;
use tokio::net::TcpListener;

use crate::{App, Route, app::Listening, dispatch::dispatch, express::RequestHead, js::JsString};

pub(crate) fn serve(app: App, port: u16) -> io::Result<()> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    runtime.block_on(accept_loop(Arc::new(app.routes), port, app.listening))
}

async fn accept_loop(
    routes: Arc<Vec<Route>>,
    port: u16,
    listening: Option<Listening>,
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
            eprintln!("nest-ultrafast: bootstrap() threw {}", thrown.describe());
        }
    }
    loop {
        let (stream, _) = listener.accept().await?;
        let routes = Arc::clone(&routes);
        tokio::spawn(async move {
            let service = service_fn(move |request| {
                let routes = Arc::clone(&routes);
                async move { Ok::<_, Infallible>(respond(&routes, request).await) }
            });
            // A broken connection only ends that connection, as in Node.
            let _ = http1::Builder::new()
                .title_case_headers(true)
                .serve_connection(TokioIo::new(stream), service)
                .await;
        });
    }
}

/// `app.listen(port)` binds every interface; prefer dual-stack IPv6 like Node.
async fn bind(port: u16) -> io::Result<TcpListener> {
    match TcpListener::bind(SocketAddr::from(([0u16; 8], port))).await {
        Ok(listener) => Ok(listener),
        Err(_) => TcpListener::bind(SocketAddr::from(([0u8; 4], port))).await,
    }
}

async fn respond(routes: &[Route], request: Request<Incoming>) -> Response<Full<Bytes>> {
    let (parts, incoming) = request.into_parts();
    let head = request_head(&parts);
    // The body parsers read the whole body; a body that breaks off is treated as empty.
    let body = match incoming.collect().await {
        Ok(collected) => collected.to_bytes(),
        Err(_) => Bytes::new(),
    };
    let outgoing = dispatch(routes, &head, &body);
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
