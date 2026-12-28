//! engine.io's long-polling transport, `polling-jsonp` included: a `GET` waits until there
//! are packets, a `POST` brings some.

use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};

use bytes::Bytes;
use tokio::sync::{Notify, oneshot};

use super::{
    encoding::{self, Encoding},
    engine::{After, Owner, Ready, Request, lock},
    http::Answer,
    options::Options,
    packet::{self, Kind, Packet},
    timers::{self, Timer},
};
use crate::{
    js::{JsString, Value, json},
    querystring,
};

/// `closeTimeout`: how long a client has to ask again before it is given up.
const CLOSE_TIMEOUT: f64 = 30_000.0;

type Headers = Vec<(String, String)>;

pub(super) struct Polling {
    options: Options,
    /// `___eio[<j>](`, for a client that loads the answers as scripts.
    jsonp: Option<String>,
    state: Mutex<State>,
}

struct State {
    ready: Ready,
    writable: bool,
    discarded: bool,
    owner: Owner,
    /// `req` and `res`: the request that waits.
    poll: Option<Poll>,
    polls: u64,
    /// `dataReq`: the one that brings packets.
    post: Option<Arc<Post>>,
    /// `shouldClose`, and the timer that does not wait for the client for ever.
    closes: Option<(After, Timer)>,
    /// The session's id, until the first answer has set the cookie.
    cookie: Option<String>,
}

struct Poll {
    number: u64,
    request: Arc<Request>,
    /// What the `cors` middleware set.
    headers: Headers,
    reply: oneshot::Sender<Answer>,
}

/// A request that brings packets.
#[derive(Default)]
pub(super) struct Post {
    /// `req.destroy()` before all of it came: its connection is cut off.
    destroyed: AtomicBool,
    cut: Notify,
}

impl Post {
    pub(super) async fn destroyed(&self) {
        while !self.destroyed.load(Ordering::SeqCst) {
            self.cut.notified().await;
        }
    }
}

/// What becomes of a request.
pub(super) enum Step {
    Answer(Answer),
    /// `Err` when nobody will answer: the connection is cut off.
    Wait(u64, oneshot::Receiver<Answer>),
    /// Its body is wanted.
    Read(Arc<Post>),
}

impl Polling {
    pub(super) fn new(options: &Options, request: &Request) -> Arc<Polling> {
        let jsonp = request.query("j").map(|j| {
            let digits = j.chars().filter(char::is_ascii_digit);
            format!("___eio[{}](", digits.collect::<String>())
        });
        Arc::new(Polling {
            options: options.clone(),
            jsonp,
            state: Mutex::new(State {
                ready: Ready::Open,
                writable: false,
                discarded: false,
                owner: Owner::Nobody,
                poll: None,
                polls: 0,
                post: None,
                closes: None,
                cookie: None,
            }),
        })
    }

    pub(super) fn is_writable(&self) -> bool {
        lock(&self.state).writable
    }

    /// The connection of the `GET` that waits is destroyed: nobody gets an answer.
    pub(super) fn cut(&self) {
        let poll = lock(&self.state).poll.take();
        drop(poll);
    }

    pub(super) fn set_owner(&self, owner: Owner) -> Owner {
        std::mem::replace(&mut lock(&self.state).owner, owner)
    }

    pub(super) fn discard(&self) {
        lock(&self.state).discarded = true;
    }

    pub(super) fn cookie_for(&self, id: &str) {
        if self.options.cookie.is_some() {
            lock(&self.state).cookie = Some(id.to_owned());
        }
    }

    fn owner(&self) -> Owner {
        lock(&self.state).owner.clone()
    }

    /// `onRequest()`, but for the `ready` event of a `GET` ([`Polling::answer_waiting`]).
    pub(super) fn request(&self, request: &Arc<Request>, headers: Headers) -> Step {
        match &*request.head.method {
            "GET" => self.poll(request, headers),
            "POST" => self.post(request, headers),
            _ => Step::Answer(Answer::empty(500, headers)),
        }
    }

    fn poll(&self, request: &Arc<Request>, headers: Headers) -> Step {
        let mut state = lock(&self.state);
        if state.poll.is_some() {
            drop(state);
            self.owner().error("overlap from client");
            return Step::Answer(Answer::empty(400, headers));
        }
        let (reply, answer) = oneshot::channel();
        state.polls += 1;
        let number = state.polls;
        state.poll = Some(Poll {
            number,
            request: Arc::clone(request),
            headers,
            reply,
        });
        state.writable = true;
        Step::Wait(number, answer)
    }

    /// `emit('ready')`: what waited for a `GET` goes out.
    pub(super) fn answer_waiting(&self) {
        self.owner().ready();
        let closes = {
            let state = lock(&self.state);
            state.writable && state.closes.is_some()
        };
        if closes {
            self.send(vec![Packet::new(Kind::Noop)]);
        }
    }

    /// The client of the `GET` is gone, or it was answered.
    pub(super) fn poll_closed(&self, number: u64) {
        let waits = lock(&self.state).poll.as_ref().map(|poll| poll.number);
        if waits == Some(number) {
            // (engine.io keeps the request: nobody asks any more.)
            self.owner().error("poll connection closed prematurely");
        }
    }

    fn post(&self, request: &Arc<Request>, headers: Headers) -> Step {
        let mut state = lock(&self.state);
        let binary = request.header_or_empty("content-type") == "application/octet-stream";
        if state.post.is_some() || binary {
            let why = if state.post.is_some() {
                "data request overlap from client"
            } else {
                "invalid content"
            };
            drop(state);
            self.owner().error(why);
            return Step::Answer(Answer::empty(400, headers));
        }
        let post = Arc::new(Post::default());
        state.post = Some(Arc::clone(&post));
        Step::Read(post)
    }

    fn post_ends(&self, post: &Arc<Post>) -> bool {
        let mut state = lock(&self.state);
        let current = state
            .post
            .as_ref()
            .is_some_and(|other| Arc::ptr_eq(other, post));
        if current {
            state.post = None;
        }
        current
    }

    /// The `POST` broke off, or `refused` says with which status and why.
    pub(super) fn post_failed(
        &self,
        post: &Arc<Post>,
        refused: Option<(u16, &'static str)>,
        headers: Headers,
    ) -> Option<Answer> {
        let Some((status, why)) = refused else {
            self.post_ends(post);
            self.owner()
                .error("data request connection closed prematurely");
            return None;
        };
        self.owner().error(why);
        self.post_ends(post);
        Some(Answer::empty(status, headers).cut())
    }

    /// All of a `POST` came.
    pub(super) fn posted(
        &self,
        post: &Arc<Post>,
        request: &Request,
        headers: Headers,
        body: &[u8],
    ) -> Answer {
        let text = JsString::from_utf8_lossy(body);
        if self.jsonp.is_some() {
            if let Some(text) = jsonp_data(&text) {
                self.on_data(&text);
            }
        } else {
            self.on_data(&text);
        }
        let own = vec![
            ("Content-Type".to_owned(), "text/html".to_owned()),
            ("Content-Length".to_owned(), "2".to_owned()),
        ];
        let headers = self.headers(request, headers, own);
        self.post_ends(post);
        Answer::whole(200, headers, Bytes::from_static(b"ok"))
    }

    fn on_data(&self, text: &JsString) {
        for packet in packet::decode_payload(text) {
            if packet.kind == Kind::Close {
                self.on_close();
            } else {
                self.owner().packet(packet);
            }
        }
    }

    fn on_close(&self) {
        if self.is_writable() {
            self.send(vec![Packet::new(Kind::Noop)]);
        }
        lock(&self.state).ready = Ready::Closed;
        self.owner().closed();
    }

    pub(super) fn send(&self, mut packets: Vec<Packet>) {
        let closes = {
            let mut state = lock(&self.state);
            state.writable = false;
            state.closes.take()
        };
        if let Some((after, timer)) = closes {
            packets.push(Packet::new(Kind::Close));
            self.closed_after(after, Some(timer));
        }
        let compress = packets.iter().any(|packet| packet.compress);
        let mut text = packet::encode_payload(&packets);
        if let Some(head) = &self.jsonp {
            text = jsonp_script(head, &text);
        }
        self.write(text.to_utf8(), compress);
    }

    /// `doWrite()`: the answer to the `GET`.
    fn write(&self, body: Vec<u8>, compress: bool) {
        let Some(poll) = lock(&self.state).poll.take() else {
            return;
        };
        let mut own = vec![(
            "Content-Type".to_owned(),
            "text/plain; charset=UTF-8".to_owned(),
        )];
        let threshold = self.options.http_compression.filter(|_| compress);
        let encoding = threshold
            .filter(|&threshold| body.len() as f64 >= threshold)
            .and_then(|_| {
                let accepted = poll.request.header_or_empty("accept-encoding");
                encoding::preferred(&accepted, &[Encoding::Gzip, Encoding::Deflate])
            });
        let answer = match encoding {
            None => {
                own.push(("Content-Length".to_owned(), body.len().to_string()));
                let headers = self.headers(&poll.request, poll.headers, own);
                Answer::whole(200, headers, body.into())
            }
            Some(encoding) => {
                own.push(("Content-Encoding".to_owned(), encoding.name().to_owned()));
                let headers = self.headers(&poll.request, poll.headers, own);
                Answer::chunked(200, headers, encoding.encode(&body).into())
            }
        };
        let _ = poll.reply.send(answer);
    }

    /// `headers()`, behind what the middleware set.
    fn headers(&self, request: &Request, mut set: Headers, own: Headers) -> Headers {
        set.extend(own);
        let agent = request.header_or_empty("user-agent");
        if agent.contains(";MSIE") || agent.contains("Trident/") {
            set.push(("X-XSS-Protection".to_owned(), "0".to_owned()));
        }
        set.push(("cache-control".to_owned(), "no-store".to_owned()));
        let id = lock(&self.state).cookie.take();
        if let (Some(id), Some(cookie)) = (id, &self.options.cookie) {
            set.push(("Set-Cookie".to_owned(), cookie.header(&id)));
        }
        set
    }

    pub(super) fn close(self: &Arc<Self>, after: After) {
        let (post, writable, discarded) = {
            let mut state = lock(&self.state);
            if state.ready != Ready::Open {
                return;
            }
            state.ready = Ready::Closing;
            (state.post.clone(), state.writable, state.discarded)
        };
        if let Some(post) = post {
            // Without effect once all of it came.
            post.destroyed.store(true, Ordering::SeqCst);
            post.cut.notify_one();
        }
        if writable {
            self.send(vec![Packet::new(Kind::Close)]);
            self.closed_after(after, None);
        } else if discarded {
            self.closed_after(after, None);
        } else {
            let polling = Arc::downgrade(self);
            let timer = timers::set(CLOSE_TIMEOUT, move || {
                let Some(polling) = polling.upgrade() else {
                    return;
                };
                let closes = lock(&polling.state).closes.take();
                if let Some((after, _)) = closes {
                    polling.closed_after(after, None);
                }
            });
            lock(&self.state).closes = Some((after, timer));
        }
    }

    /// `onClose` of `doClose()`
    fn closed_after(&self, after: After, timer: Option<Timer>) {
        timers::clear(timer);
        after.run();
        self.on_close();
    }
}

/// The packets in the form of a `POST` of `polling-jsonp`: line ends came escaped.
fn jsonp_data(body: &JsString) -> Option<JsString> {
    const BACKSLASH: u16 = b'\\' as u16;
    let Ok(Value::String(data)) =
        Value::from_object(querystring::parse(body)).get(&JsString::from("d"))
    else {
        return None;
    };
    // `/(\\)?\\n/g`: `\n` is a line end, `\\n` stays.
    let units = data.units();
    let mut first = Vec::with_capacity(units.len());
    let mut at = 0;
    while at < units.len() {
        match units[at..] {
            [BACKSLASH, BACKSLASH, 0x6e, ..] => {
                first.extend_from_slice(&units[at..at + 3]);
                at += 3;
            }
            [BACKSLASH, 0x6e, ..] => {
                first.push(0x0a);
                at += 2;
            }
            [unit, ..] => {
                first.push(unit);
                at += 1;
            }
            [] => unreachable!("`at` is inside"),
        }
    }
    // `/\\\\n/g`: then `\\n` is `\n`.
    let mut second = Vec::with_capacity(first.len());
    let mut at = 0;
    while at < first.len() {
        if first[at..].starts_with(&[BACKSLASH, BACKSLASH, 0x6e]) {
            second.extend_from_slice(&[BACKSLASH, 0x6e]);
            at += 3;
        } else {
            second.push(first[at]);
            at += 1;
        }
    }
    Some(JsString::from_units(second))
}

fn jsonp_script(head: &str, text: &JsString) -> JsString {
    let mut script = JsString::from(head);
    let mut quoted = JsString::new();
    json::quote(text, &mut quoted);
    for &unit in quoted.units() {
        match unit {
            0x2028 => script.push_str("\\u2028"),
            0x2029 => script.push_str("\\u2029"),
            unit => script.push_unit(unit),
        }
    }
    script.push_str(");");
    script
}
