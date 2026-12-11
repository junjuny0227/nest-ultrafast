//! The HTTP/1.1 listener (hyper on a multi-threaded tokio runtime).

use std::{convert::Infallible, io, net::SocketAddr, sync::Arc};

use bytes::Bytes;
use http_body_util::Full;
use hyper::{Request, Response, body::Incoming, server::conn::http1, service::service_fn};
use hyper_util::rt::TokioIo;
use tokio::net::TcpListener;

use crate::{App, Route, dispatch::dispatch, express::RequestHead};

pub(crate) fn serve(app: App, port: u16) -> io::Result<()> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    runtime.block_on(accept_loop(Arc::new(app.routes), port))
}

async fn accept_loop(routes: Arc<Vec<Route>>, port: u16) -> io::Result<()> {
    let listener = bind(port).await?;
    eprintln!("nest-ultrafast: listening on port {port}");
    loop {
        let (stream, _) = listener.accept().await?;
        let routes = Arc::clone(&routes);
        tokio::spawn(async move {
            let service = service_fn(move |request| {
                let routes = Arc::clone(&routes);
                async move { Ok::<_, Infallible>(respond(&routes, &request)) }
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

fn respond(routes: &[Route], request: &Request<Incoming>) -> Response<Full<Bytes>> {
    let outgoing = dispatch(routes, &request_head(request));
    let mut response = Response::builder().status(outgoing.status);
    for (name, value) in &outgoing.headers {
        response = response.header(*name, value);
    }
    response
        .body(Full::new(Bytes::from(outgoing.body)))
        .expect("status and headers come from the dispatcher and are valid")
}

fn request_head(request: &Request<Incoming>) -> RequestHead {
    let mut headers: Vec<(String, String)> = Vec::new();
    for (name, value) in request.headers() {
        let value = String::from_utf8_lossy(value.as_bytes()).into_owned();
        match headers.iter_mut().find(|(key, _)| key == name.as_str()) {
            Some((_, joined)) => {
                joined.push_str(", ");
                joined.push_str(&value);
            }
            None => headers.push((name.as_str().to_owned(), value)),
        }
    }
    RequestHead {
        method: request.method().as_str().to_owned(),
        original_url: request
            .uri()
            .path_and_query()
            .map_or_else(|| "/".to_owned(), |pq| pq.as_str().to_owned()),
        headers,
    }
}
