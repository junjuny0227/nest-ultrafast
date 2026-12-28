//! Where the servers meet HTTP: which requests are theirs, and their answers.

use std::{sync::Arc, time::Duration};

use bytes::{Bytes, BytesMut};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use super::{
    Server, bundle,
    engine::{Listener, Refusal, Request, Transport, WebSocket},
    options::TransportName,
    polling::{Polling, Post, Step},
    turn,
};
use crate::{
    cors::Applied,
    express::RequestHead,
    js::promise::queue_microtask,
    payload::{Broken, Payload},
    wire::{Talk, Upgraded},
    ws,
};

type Headers = Vec<(String, String)>;

/// `destroyUpgradeTimeout`
const DESTROY_UPGRADE: Duration = Duration::from_secs(1);
/// ws's own limits, which engine.io leaves alone.
const CLOSE_TIMEOUT: Duration = Duration::from_secs(30);

/// An answer. Header names go out as they are written here, in whatever case.
#[derive(Debug)]
pub(crate) struct Answer {
    pub(crate) status: u16,
    pub(crate) headers: Headers,
    pub(crate) body: Bytes,
    /// No `Content-Length` was set.
    pub(crate) chunked: bool,
    /// `req.destroy()` behind the answer: the connection ends with it.
    pub(crate) cut: bool,
}

impl Answer {
    pub(super) fn whole(status: u16, headers: Headers, body: Bytes) -> Answer {
        Answer {
            status,
            headers,
            body,
            chunked: false,
            cut: false,
        }
    }

    pub(super) fn chunked(status: u16, headers: Headers, body: Bytes) -> Answer {
        Answer {
            chunked: true,
            ..Answer::whole(status, headers, body)
        }
    }

    /// `res.writeHead(status); res.end()`
    pub(super) fn empty(status: u16, headers: Headers) -> Answer {
        Answer::chunked(status, headers, Bytes::new())
    }

    pub(super) fn cut(mut self) -> Answer {
        self.cut = true;
        self
    }

    /// `abortRequest()`
    fn refusal(refusal: Refusal, mut headers: Headers) -> Answer {
        let (code, message) = (refusal as u8, refusal.message());
        let body = format!(r#"{{"code":{code},"message":"{message}"}}"#);
        headers.push(("Content-Type".to_owned(), "application/json".to_owned()));
        Answer::chunked(400, headers, body.into())
    }
}

/// The servers on one port, in the order they were attached.
#[derive(Clone)]
pub struct Attached(pub(super) Arc<Vec<Arc<Server>>>);

/// A request that one of them takes.
pub(crate) struct Taken {
    server: Arc<Server>,
    /// A file of the browser's client, else it is engine.io's.
    file: Option<&'static bundle::File>,
}

impl Attached {
    pub fn new(servers: Vec<Arc<Server>>) -> Attached {
        Attached(Arc::new(servers))
    }

    /// Whether `request` is for one of the servers, not for Express: they look at the
    /// target as it came, the last one attached first.
    pub(crate) fn takes(&self, request: &RequestHead) -> Option<Taken> {
        if request.absolute.is_some() {
            return None;
        }
        let url = &request.original_url;
        self.0.iter().rev().find_map(|server| {
            let options = &server.engine.options;
            let path = options.path();
            if options.serve_client
                && let Some(rest) = url.strip_prefix(path)
                && let Some(name) = rest.get(1..)
                && let Some(file) = bundle::file(name.split('?').next().unwrap_or_default())
            {
                return Some(Taken {
                    server: Arc::clone(server),
                    file: Some(file),
                });
            }
            let engine = url.starts_with(&options.engine_path());
            engine.then(|| Taken {
                server: Arc::clone(server),
                file: None,
            })
        })
    }

    /// Whether anybody listens to the `upgrade` event. Without that Node treats such a
    /// request as any other.
    pub(crate) fn hears_upgrades(&self) -> bool {
        self.0.iter().any(|server| server.hears_upgrades())
    }

    pub(super) fn servers(&self) -> &[Arc<Server>] {
        &self.0
    }

    /// Takes a request for an upgrade, for as long as the connection lasts.
    pub(crate) async fn upgrade(&self, upgraded: Upgraded, remote_address: String) {
        let Some(head) = ws::request(&upgraded.head, remote_address) else {
            let answer = "HTTP/1.1 400 Bad Request\r\nConnection: close\r\n\r\n";
            return ws::refuse(upgraded.socket, answer).await;
        };
        let url = &head.original_url;
        let mut servers = self.0.iter().filter(|server| server.hears_upgrades());
        match servers.find(|server| url.starts_with(&server.engine.options.engine_path())) {
            Some(server) => take(server, head, upgraded).await,
            None => {
                // Somebody else might want it, so engine.io waits before it ends the socket.
                let mut socket = upgraded.socket;
                tokio::time::sleep(DESTROY_UPGRADE).await;
                let _ = socket.shutdown().await;
                let _ = tokio::time::timeout(CLOSE_TIMEOUT, async {
                    let mut dropped = [0; 1024];
                    while matches!(socket.read(&mut dropped).await, Ok(1..)) {}
                })
                .await;
            }
        }
    }
}

/// The `cors` middleware: the headers it sets, or its answer to a preflight.
fn cors(server: &Server, request: &RequestHead) -> Result<Headers, Answer> {
    let Some(cors) = &server.engine.options.cors else {
        return Ok(Vec::new());
    };
    match cors.apply(request) {
        Applied::Next(headers) => Ok(headers),
        Applied::Answered(outgoing) => {
            // Express's own come first, and there is no Express here.
            let express = crate::settings::init_headers().len();
            let headers = outgoing.headers.into_iter().skip(express).collect();
            Err(Answer::whole(outgoing.status, headers, Bytes::new()))
        }
    }
}

/// `handleRequest()`, or `serve()` of the client's files. `Err`: the connection ends
/// without an answer.
pub(crate) async fn respond(
    taken: Taken,
    head: RequestHead,
    payload: &mut Option<Payload>,
    talk: &Arc<Talk>,
) -> Result<Answer, Broken> {
    let Taken { server, file } = &taken;
    let headers = match cors(server, &head) {
        Ok(headers) => headers,
        Err(preflight) => return Ok(preflight),
    };
    let request = Request::new(head);
    if let Some(file) = file {
        return Ok(file.answer(&request, headers));
    }
    let (step, polling) = match turn(|| begin(server, &request, &headers)) {
        Ok(begun) => begun,
        Err(refusal) => return Ok(Answer::refusal(refusal, headers)),
    };
    let answer = match step {
        Step::Answer(answer) => Some(answer),
        Step::Wait(number, answer) => {
            let mut waits = Waits {
                polling: Some(polling),
                number,
            };
            talk.park(true);
            let answer = answer.await;
            talk.park(false);
            waits.polling = None;
            answer.ok()
        }
        Step::Read(post) => {
            let reads = Reads {
                polling: Some(polling),
                post,
            };
            reads.read(server, &request, headers, payload).await?
        }
    };
    answer.ok_or_else(|| {
        talk.cut();
        Broken
    })
}

/// A request of a session, or for a new one.
fn begin(
    server: &Arc<Server>,
    request: &Arc<Request>,
    headers: &Headers,
) -> Result<(Step, Arc<Polling>), Refusal> {
    let engine = &server.engine;
    engine.verify(request, false)?;
    if let Some(sid) = request.sid() {
        let session = engine.session(sid).ok_or(Refusal::UnknownSid)?;
        let Transport::Polling(polling) = session.transport() else {
            return Err(Refusal::BadRequest);
        };
        let step = polling.request(request, headers.clone());
        if matches!(step, Step::Wait(..)) {
            polling.answer_waiting();
        }
        return Ok((step, polling));
    }
    if request.query("EIO") != Some("4") {
        return Err(Refusal::UnsupportedProtocolVersion);
    }
    let polling = Polling::new(&engine.options, request);
    let transport = Transport::Polling(Arc::clone(&polling));
    let step = engine.handshake(transport, request, headers.clone());
    Ok((step.expect("it polls"), polling))
}

/// A `GET` that waits. Dropped before it has its answer, the client is gone.
struct Waits {
    polling: Option<Arc<Polling>>,
    number: u64,
}

impl Drop for Waits {
    fn drop(&mut self) {
        if let Some(polling) = self.polling.take() {
            let number = self.number;
            crate::io::runtime().spawn_blocking(move || {
                turn(|| polling.poll_closed(number));
            });
        }
    }
}

/// A `POST` whose body comes. Dropped before, the client is gone.
struct Reads {
    polling: Option<Arc<Polling>>,
    post: Arc<Post>,
}

impl Reads {
    async fn read(
        mut self,
        server: &Server,
        request: &Request,
        headers: Headers,
        payload: &mut Option<Payload>,
    ) -> Result<Option<Answer>, Broken> {
        let polling = self.polling.clone().expect("the body was not read");
        let options = &server.engine.options;
        let limit = options.max_http_buffer_size;
        let body = async {
            let mut body = BytesMut::new();
            let mut chunks = 0;
            while let Some(payload) = payload {
                let Some(chunk) = payload.next().await? else {
                    break;
                };
                body.extend_from_slice(&chunk);
                chunks += 1;
                if body.len() as f64 > limit {
                    return Ok(Err((413, "payload too large")));
                }
                if chunks > options.max_buffered_chunks {
                    return Ok(Err((413, "too many chunks")));
                }
            }
            Ok(Ok(body))
        };
        let timeout = Duration::from_secs_f64(options.http_request_body_timeout / 1000.0);
        let read: Result<Result<BytesMut, (u16, &'static str)>, Broken> = tokio::select! {
            read = body => read,
            () = self.post.destroyed() => {
                self.polling = None;
                return Ok(None);
            }
            () = tokio::time::sleep(timeout) => Ok(Err((408, "http request timeout"))),
        };
        self.polling = None;
        let post = &self.post;
        match read {
            Ok(Ok(body)) => Ok(Some(turn(|| polling.posted(post, request, headers, &body)))),
            Ok(Err(why)) => Ok(turn(|| polling.post_failed(post, Some(why), headers))),
            Err(Broken) => {
                turn(|| polling.post_failed(post, None, headers));
                Err(Broken)
            }
        }
    }
}

impl Drop for Reads {
    fn drop(&mut self) {
        if let Some(polling) = self.polling.take() {
            let post = Arc::clone(&self.post);
            crate::io::runtime().spawn_blocking(move || {
                turn(|| polling.post_failed(&post, None, Vec::new()));
            });
        }
    }
}

/// `abortUpgrade()`
fn refusal(refusal: Refusal) -> String {
    let message = refusal.message();
    format!(
        "HTTP/1.1 400 Bad Request\r\nConnection: close\r\nContent-type: text/html\r\nContent-Length: {}\r\n\r\n{message}",
        message.len()
    )
}

/// `handleUpgrade()`
async fn take(server: &Arc<Server>, head: RequestHead, upgraded: Upgraded) {
    let options = &server.engine.options;
    let Ok(headers) = cors(server, &head) else {
        // The middleware's answer has nowhere to go: `socket.destroy()`.
        return;
    };
    let request = Request::new(head);
    if let Err(refused) = turn(|| server.engine.verify(&request, true)) {
        return ws::refuse(upgraded.socket, &refusal(refused)).await;
    }
    let accepted = match ws::accept(&request.head, options.ws) {
        Ok(accepted) => accepted,
        Err(answer) => return ws::refuse(upgraded.socket, &answer).await,
    };
    if server.engine.is_closed() {
        let answer = ws::refusal(503, "Service Unavailable", "");
        return ws::refuse(upgraded.socket, &answer).await;
    }
    let mut answer = accepted.head;
    answer.truncate(answer.len() - 2);
    for (name, value) in headers {
        answer.push_str(&format!("{name}: {value}\r\n"));
    }
    answer.push_str("\r\n");
    let polls = request.query("transport") == Some(TransportName::Polling.name());
    let fresh = request.sid().is_none();
    if !polls && fresh && request.query("EIO") != Some("4") {
        // ws took the request already, so this answer follows its own.
        answer.push_str(&refusal(Refusal::UnsupportedProtocolVersion));
        return ws::refuse(upgraded.socket, &answer).await;
    }
    let transport = WebSocket::new(&request, {
        let (server, request) = (Arc::clone(server), Arc::clone(&request));
        move |socket| {
            if polls {
                return socket.close(super::engine::After::Nothing);
            }
            let transport = Transport::WebSocket(Arc::clone(&socket));
            if let Some(sid) = request.sid() {
                match server.engine.session(sid) {
                    Some(session) if !session.upgrades() => session.maybe_upgrade(transport),
                    _ => socket.close(super::engine::After::Nothing),
                }
                return;
            }
            let handshake = {
                let server = Arc::clone(&server);
                move || {
                    server.engine.handshake(transport, &request, Vec::new());
                }
            };
            // `await this.generateId()`. What came in one packet with the request is read
            // in `process.nextTick()`, in front of that: nobody listens yet, and it is
            // lost. Behind the middleware all of this is a microtask, which comes first.
            if server.engine.options.cors.is_some() {
                handshake();
            } else {
                queue_microtask(handshake);
            }
        }
    });
    let connection = ws::Server::with_max_chunks(
        Arc::new(Listener(transport)),
        ws::Options {
            max_payload: options.max_http_buffer_size as i32 as u64,
            close_timeout: CLOSE_TIMEOUT,
            max_send_buffer: 0,
        },
        options.ws,
        options.max_buffered_chunks,
    );
    connection.serve(&request.head, answer, upgraded).await;
}
