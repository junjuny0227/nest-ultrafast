//! Nest's event-stream response (`@Sse()`, M20): `RouterResponseController.sse()` and
//! the `SseStream` of @nestjs/core 12.5.0 and later (the frontend refuses `@Sse()`
//! with an older core: the stream's headers, ids, framing and error events changed in
//! 12.0.2, 12.1.3, 12.2.0, 12.3.0 and 12.5.0).
//!
//! What it does, in Node's order:
//!
//! - the handler's promise settles with the Observable ([`crate::js::rx::Stream`]),
//!   which is subscribed at once (`of`/`from` emit while subscribing); then a 0 ms timer
//!   commits the headers if no event did so first;
//! - committing writes the status the route set, the headers set before (`X-Powered-By`,
//!   `@Header()`, the application's middleware) with Nest's event-stream headers
//!   (`Content-Type: text/event-stream`, `Connection: keep-alive`, `Cache-Control`,
//!   `Pragma`, `Expires`, `X-Accel-Buffering`) set over them, then a first `\n`;
//! - each value becomes a message (`{ data: value }` for a primitive, `data` serialized
//!   as JSON unless it is a string or nil) and is written in turn (`concatMap`), with an
//!   `id` counted per response when it has none and is not a comment only;
//! - completion ends the response (committing the headers first for a producer that
//!   sent nothing); an error before the headers are out goes to the exception filters
//!   (a normal error response), after that it is written as an `error` event (an
//!   HttpException's message, the status text of one that wraps an Error, `Internal
//!   server error` otherwise, logged by `RouterResponseController` unless it is an
//!   HttpException) and the response ends;
//! - a client that goes away unsubscribes the producer (its timer is cleared) and
//!   nothing is written any more; a HEAD request ends once the headers are out.
//!
//! Writes reach the client in the chunks Node's chunked encoding makes: Node corks the
//! socket at a write and uncorks it on the next tick, so what is written before that
//! (the first `\n` and the event that committed the headers, or an error event right
//! after a write) is one chunk. Here the pending bytes go out from a microtask queued at
//! the first of them, ahead of the write's own continuation, as Node's tick queue runs
//! the uncork before the write callback.
//!
//! Not reproduced (docs/diagnostics.md, Known differences): what Node does for a client
//! that stops reading (`maxPendingDataLength`, the writes it yields every 1024 events)
//! and for requests pipelined behind an open stream (the paused-socket probe).

use std::{
    collections::VecDeque,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use bytes::Bytes;
use tokio::sync::{mpsc, oneshot};

use crate::{
    exception::{CaughtRead, Thrown},
    express::{Outgoing, RequestHead},
    js::{
        JsString, Value, json,
        promise::{Promise, Settled},
        rx::{Sink, Stream, Subscription},
    },
    log::{self, Level},
    request::Request,
};

/// What the server sends: the head (and the whole body of a normal reply) and, for an
/// event stream, its body as it is written.
pub(crate) struct Streamed {
    pub outgoing: Outgoing,
    pub body: Option<mpsc::UnboundedReceiver<Bytes>>,
    /// A HEAD response: neither a body nor its length or encoding is sent.
    pub head: bool,
}

/// Nest's event-stream headers, in `SseStream.commitHeaders()`'s order.
const SSE_HEADERS: [(&str, &str); 6] = [
    ("Content-Type", "text/event-stream"),
    ("Connection", "keep-alive"),
    (
        "Cache-Control",
        "private, no-cache, no-store, must-revalidate, max-age=0, no-transform",
    ),
    ("Pragma", "no-cache"),
    ("Expires", "0"),
    ("X-Accel-Buffering", "no"),
];

/// One event-stream response.
pub(crate) struct Sse {
    request: RequestHead,
    input: Arc<Request>,
    status: u16,
    route_headers: Vec<(String, String)>,
    /// The request whose response the application's middleware changed: the head is
    /// written from a timer or a microtask, where the scope of the request's own dispatch
    /// ([`crate::settings::base_scope`]) is over.
    base: Option<Arc<Request>>,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    /// The reply, until the headers are committed or an exception filter answers.
    reply: Option<oneshot::Sender<Streamed>>,
    /// The body, once the headers are committed, until the response ends.
    body: Option<mpsc::UnboundedSender<Bytes>>,
    /// Told when the response ends, so that the disconnect watcher lets the body go.
    ended: Option<oneshot::Sender<()>>,
    /// Nest's `settled`: completion, an error or the client's leaving ended it.
    settled: bool,
    committed: bool,
    /// `SseStream.lastEventId` (`null`, counted up from 1).
    last_id: f64,
    /// `concatMapWrites`: the messages waiting, whether one is being written, whether
    /// the producer completed, whether it was torn down.
    queue: VecDeque<Value>,
    writing: bool,
    source_complete: bool,
    closed: bool,
    /// Bytes written since the socket was corked, and whether the uncork is queued.
    pending: Vec<u8>,
    flush_queued: bool,
    end_requested: bool,
    subscription: Option<Arc<Subscription>>,
    /// The 0 ms timer that commits the headers, cleared with the subscription: under load
    /// its turn comes late, and the timers of ended streams would pile up.
    timer: Option<u64>,
}

/// Starts the event stream of a route whose handler settled with `settled`; the reply
/// goes out through `reply` once Nest would write its head.
pub(crate) fn start(
    request: RequestHead,
    input: Arc<Request>,
    status: u16,
    route_headers: Vec<(String, String)>,
    base: Option<Arc<Request>>,
    settled: Settled,
    reply: oneshot::Sender<Streamed>,
) {
    let sse = Arc::new(Sse {
        request,
        input,
        status,
        route_headers,
        base,
        state: Mutex::new(State {
            reply: Some(reply),
            ..State::default()
        }),
    });
    let stream = match settled {
        Ok(Value::Observable(observable)) => match observable.stream() {
            Some(stream) => Arc::clone(stream),
            None => {
                return sse.fail(Thrown::unsupported(
                    "an `@Sse()` handler that returns `next.handle()`".to_owned(),
                ));
            }
        },
        // `assertObservable()`: the frontend lets only Observables be returned.
        Ok(_) => {
            return sse.fail(Thrown::unsupported(
                "an `@Sse()` handler that returns no Observable".to_owned(),
            ));
        }
        Err(thrown) => return sse.fail(thrown),
    };
    let sink: Arc<dyn Sink> = Arc::new(Producer(Arc::clone(&sse)));
    let subscription = Stream::subscribe(&stream, sink);
    {
        let mut state = sse.lock();
        if state.settled {
            drop(state);
            subscription.unsubscribe();
        } else {
            state.subscription = Some(subscription);
        }
    }
    // `setTimeout(() => commitHeaders(), 0)`, which does nothing once the stream ended.
    let mut state = sse.lock();
    if !state.settled {
        let timer = Arc::downgrade(&sse);
        state.timer = Some(crate::js::timers::callback(
            0.0,
            false,
            false,
            Arc::new(move || {
                if let Some(sse) = timer.upgrade() {
                    sse.commit_timer();
                }
            }),
        ));
    }
}

/// The producer's subscriber: Nest's `map` (the message), `concatMapWrites` and
/// `catchError`.
struct Producer(Arc<Sse>);

impl Sink for Producer {
    fn next(&self, value: Value) {
        let sse = &self.0;
        match message_of(value) {
            Ok(message) => {
                let write = {
                    let mut state = sse.lock();
                    if state.closed {
                        return;
                    }
                    state.queue.push_back(message);
                    !state.writing
                };
                if write {
                    sse.write_next();
                }
            }
            // An error of Nest's `map` (`JSON.stringify`): the producer is torn down.
            Err(thrown) => {
                if let Some(subscription) = sse.lock().subscription.clone() {
                    subscription.unsubscribe();
                }
                sse.caught(thrown);
            }
        }
    }

    fn error(&self, thrown: Thrown) {
        self.0.caught(thrown);
    }

    fn complete(&self) {
        let sse = &self.0;
        let done = {
            let mut state = sse.lock();
            state.source_complete = true;
            !state.writing && !state.closed
        };
        if done {
            sse.write_next();
        }
    }
}

impl Sse {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// `concatMapWrites`' `writeNext()`: the next waiting message, or the completion
    /// once none waits and the producer completed.
    fn write_next(self: &Arc<Self>) {
        let message = {
            let mut state = self.lock();
            if state.closed {
                return;
            }
            match state.queue.pop_front() {
                Some(message) => {
                    state.writing = true;
                    message
                }
                None => {
                    state.writing = false;
                    if !state.source_complete {
                        return;
                    }
                    state.closed = true;
                    drop(state);
                    return self.completed();
                }
            }
        };
        let written = self.write_message(&message);
        // Before core 12.1.3 the text is made inside the stream, where a throw leaves the
        // response stalled; nest-ultrafast ends it instead (below).
        if let Err(thrown) = &written
            && !crate::releases::get().sse_message_copy
        {
            self.lock().closed = true;
            self.teardown();
            return self.refused_after_headers(thrown);
        }
        // The write's callback (`process.nextTick(cb)`), then the promise `then()`.
        let sse = Arc::clone(self);
        after_microtask(move || match written {
            Ok(()) => sse.write_next(),
            Err(thrown) => {
                sse.lock().closed = true;
                if let Some(subscription) = sse.lock().subscription.clone() {
                    subscription.unsubscribe();
                }
                sse.caught_after_close(thrown);
            }
        });
    }

    /// `SseStream.writeMessage()`: an `id` for a message without one (on a copy; before
    /// core 12.1.3, on the message itself), the text, then the write (which commits the
    /// headers first).
    fn write_message(self: &Arc<Self>, message: &Value) -> Result<(), Thrown> {
        let field = |name: &str| {
            message
                .get(&JsString::from(name))
                .unwrap_or(Value::Undefined)
        };
        let comment_only = !field("comment").is_nullish()
            && matches!(field("data"), Value::Undefined)
            && matches!(field("type"), Value::Undefined)
            && matches!(field("retry"), Value::Undefined);
        let id = if field("id").is_nullish() && !comment_only {
            let id = {
                let mut state = self.lock();
                state.last_id += 1.0;
                Value::str(&crate::js::number::to_string(state.last_id))
            };
            if !crate::releases::get().sse_message_copy {
                // `message.id = this.lastEventId.toString()`
                match message {
                    Value::Object(_) => {
                        crate::js::set(message, "id", id.clone())?;
                    }
                    _ => {
                        return Err(Thrown::unsupported(
                            "an event without `id` that is no plain object, before @nestjs/core 12.1.3,"
                                .to_owned(),
                        ));
                    }
                }
            }
            id
        } else {
            field("id")
        };
        let text = format_message(
            &field("type"),
            &id,
            &field("retry"),
            &field("comment"),
            &field("data"),
        )?;
        self.write(text.as_bytes());
        Ok(())
    }

    /// A write to the stream: the headers first, if they are not out yet.
    fn write(self: &Arc<Self>, bytes: &[u8]) {
        self.commit_headers();
        self.push(bytes);
    }

    /// Bytes for the client, in the chunk the next uncork sends.
    fn push(self: &Arc<Self>, bytes: &[u8]) {
        let queue = {
            let mut state = self.lock();
            if state.body.is_none() || bytes.is_empty() {
                return;
            }
            state.pending.extend_from_slice(bytes);
            !std::mem::replace(&mut state.flush_queued, true)
        };
        if queue {
            let sse = Arc::clone(self);
            after_microtask(move || sse.flush());
        }
    }

    /// The uncork: what was written since goes out as one chunk.
    fn flush(&self) {
        let mut state = self.lock();
        state.flush_queued = false;
        let pending = std::mem::take(&mut state.pending);
        if let Some(body) = &state.body
            && !pending.is_empty()
        {
            let _ = body.send(Bytes::from(pending));
        }
        if state.end_requested {
            close(&mut state);
        }
    }

    /// `res.getHeaders()`: what Express, the application's middleware, the guards and
    /// `@Header()` set (`cors` alone: the server adds its headers).
    fn headers(&self) -> crate::response::Out {
        let _base = crate::settings::base_scope(self.base.clone());
        self.input.out()
    }

    /// `SseStream.commitHeaders()`: the status and the headers, then `\n`.
    fn commit_headers(self: &Arc<Self>) {
        let reply = {
            let mut state = self.lock();
            if state.committed {
                return;
            }
            state.committed = true;
            state.reply.take()
        };
        let Some(reply) = reply else { return };
        // `writeHead(status, { ...res.getHeaders(), ...sseHeaders })`: the headers set
        // before, under the lower-case names `getHeaders()` gives them (Node's
        // `setHeader()` renames a header it replaces, in its place), then Nest's.
        let mut headers = self.headers();
        for (name, _) in &mut headers.headers {
            name.make_ascii_lowercase();
        }
        let copy = crate::releases::get().sse_message_copy;
        for (name, value) in SSE_HEADERS {
            // `Expire: 0` before core 12.1.3.
            let name = if name == "Expires" && !copy {
                "Expire"
            } else {
                name
            };
            headers.set(name, vec![value.to_owned()]);
        }
        // Then Node's own, in its order: `Date`, and `Transfer-Encoding: chunked` for a
        // response with a body (Nest's `Connection` keeps Node's `Keep-Alive` out).
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0.0, |d| (d.as_secs() * 1000) as f64);
        headers.set("Date", vec![crate::js::date::utc_string(now)]);
        if self.request.method != "HEAD" {
            headers.set("Transfer-Encoding", vec!["chunked".to_owned()]);
        }
        let outgoing = Outgoing {
            status: self.status,
            headers: headers.lines(),
            body: Vec::new(),
        };
        // A HEAD response has no body: Node sends the head, and ends it when Nest does.
        if self.request.method == "HEAD" {
            let _ = reply.send(Streamed {
                outgoing,
                body: None,
                head: true,
            });
            return;
        }
        let (send, receive) = mpsc::unbounded_channel();
        let (ended, ended_wait) = oneshot::channel();
        let watch = send.clone();
        {
            let mut state = self.lock();
            state.body = Some(send);
            state.ended = Some(ended);
        }
        let streamed = Streamed {
            outgoing,
            body: Some(receive),
            head: false,
        };
        if reply.send(streamed).is_err() {
            // The connection is gone already.
            self.client_left();
            return;
        }
        // The socket's `close`: the client went away before the response ended.
        let sse = Arc::clone(self);
        crate::io::runtime().spawn(async move {
            tokio::select! {
                () = watch.closed() => {
                    let _ = tokio::task::spawn_blocking(move || {
                        let _realm = crate::realm::enter();
                        sse.client_left();
                        crate::js::run_microtasks();
                    })
                    .await;
                }
                _ = ended_wait => {}
            }
        });
        self.push(b"\n");
    }

    /// The 0 ms timer after subscribing: the headers, and the end of a HEAD response.
    fn commit_timer(self: &Arc<Self>) {
        {
            let mut state = self.lock();
            state.timer = None;
            if state.settled {
                return;
            }
        }
        self.commit_headers();
        if self.request.method == "HEAD" {
            self.lock().settled = true;
            self.end();
        }
    }

    /// The producer completed and every message is written: the headers (a producer
    /// that sent nothing still gets them; before core 12.1.3 its response ends as an
    /// empty 200), then the end.
    fn completed(self: &Arc<Self>) {
        if self.lock().settled {
            return;
        }
        if !crate::releases::get().sse_message_copy {
            let reply = {
                let mut state = self.lock();
                state.settled = true;
                state.reply.take()
            };
            // `stream.end()` before any write: the pipe ends the response, and Node sends
            // the status and the headers set so far with `Content-Length: 0`.
            if let Some(reply) = reply {
                self.lock().committed = true;
                let _ = reply.send(Streamed {
                    outgoing: Outgoing {
                        status: self.status,
                        headers: self.headers().lines(),
                        body: Vec::new(),
                    },
                    body: None,
                    head: false,
                });
            }
            return self.end();
        }
        self.commit_headers();
        self.lock().settled = true;
        self.end();
    }

    /// An error of the producer (or of a write): `catchError()`.
    fn caught(self: &Arc<Self>, thrown: Thrown) {
        let mut state = self.lock();
        if state.closed {
            return;
        }
        state.closed = true;
        state.queue.clear();
        drop(state);
        self.caught_after_close(thrown);
    }

    fn caught_after_close(self: &Arc<Self>, thrown: Thrown) {
        if self.lock().settled {
            return;
        }
        if !self.lock().committed {
            return self.fail(thrown);
        }
        if !crate::releases::get().sse_error_event {
            // Before core 12.2.0: `err instanceof Error ? err.message : err`, no log line.
            let data = match &thrown {
                Thrown::Http { .. } | Thrown::Error(_) => {
                    match Arc::new(thrown.clone()).read(CaughtRead::Message) {
                        Ok(message) => message,
                        Err(refused) => return self.refused_after_headers(&refused),
                    }
                }
                Thrown::String(text) => Value::String(text.clone()),
                Thrown::Unsupported(_) => return self.refused_after_headers(&thrown),
                Thrown::Exit(_) => return,
            };
            return self.error_event(data);
        }
        let data = match &thrown {
            Thrown::Http {
                status, response, ..
            } => {
                if log::error_of(response).is_some() {
                    Value::str(crate::middleware::status_text(*status).unwrap_or("Error"))
                } else {
                    match Arc::new(thrown.clone()).read(CaughtRead::Message) {
                        Ok(message) => message,
                        Err(refused) => return self.refused_after_headers(&refused),
                    }
                }
            }
            Thrown::Error(_) | Thrown::String(_) => Value::str("Internal server error"),
            Thrown::Unsupported(_) => return self.refused_after_headers(&thrown),
            Thrown::Exit(_) => return,
        };
        match &thrown {
            Thrown::Http { .. } => {}
            Thrown::String(text) => {
                log::nest(
                    Level::Error,
                    "RouterResponseController",
                    &text.to_string_lossy(),
                );
            }
            _ => match thrown.printed() {
                Some(_) => log::nest_error(
                    "RouterResponseController",
                    &thrown.text().unwrap_or_default(),
                ),
                None => eprintln!(
                    "nest-ultrafast: {} {}: Nest's `RouterResponseController` entry for the error of the event stream is not reproduced: {}",
                    self.request.method,
                    self.request.original_url,
                    crate::js::inspect::not_printed(&thrown)
                ),
            },
        }
        self.error_event(data);
    }

    /// `writeMessage({ type: 'error', data })`, then `EMPTY` completes.
    fn error_event(self: &Arc<Self>, data: Value) {
        let message = Value::object(vec![("type", Value::str("error")), ("data", data)]);
        if let Err(thrown) = self.write_message(&message) {
            return self.refused_after_headers(&thrown);
        }
        self.completed();
    }

    /// A refusal once the headers are out: no answer can say so any more; the stream
    /// ends, and the binary says why on stderr.
    fn refused_after_headers(self: &Arc<Self>, thrown: &Thrown) {
        eprintln!(
            "nest-ultrafast: {} {}: ended the event stream, which Nest would have gone on with: {}",
            self.request.method,
            self.request.original_url,
            match thrown {
                Thrown::Unsupported(what) => format!("{what} is not supported"),
                other => other.text().unwrap_or_default(),
            }
        );
        self.lock().settled = true;
        self.end();
    }

    /// `fail()`: before the headers are out, the exception filters answer.
    fn fail(self: &Arc<Self>, thrown: Thrown) {
        let reply = {
            let mut state = self.lock();
            state.settled = true;
            state.closed = true;
            state.reply.take()
        };
        self.teardown();
        if let Some(reply) = reply {
            let _base = crate::settings::base_scope(self.base.clone());
            let headers = self.input.reply_headers(&self.route_headers);
            let outgoing = crate::dispatch::reply_thrown(&self.request, &headers, &thrown);
            let _ = reply.send(Streamed {
                outgoing,
                body: None,
                head: false,
            });
        }
    }

    /// The client went away (`onClose`): the producer is torn down, nothing more is
    /// written.
    fn client_left(self: &Arc<Self>) {
        {
            let mut state = self.lock();
            if state.settled {
                return;
            }
            state.settled = true;
            state.closed = true;
            state.queue.clear();
        }
        self.teardown();
        let mut state = self.lock();
        state.pending.clear();
        close(&mut state);
    }

    fn teardown(&self) {
        let (subscription, timer) = {
            let mut state = self.lock();
            (state.subscription.take(), state.timer.take())
        };
        if let Some(subscription) = subscription {
            subscription.unsubscribe();
        }
        if let Some(timer) = timer {
            crate::js::timers::cancel(timer);
        }
    }

    /// `stream.end()`: the response ends once what is pending went out. The producer is
    /// let go: the subscription holds the stream, and the stream held the subscription.
    fn end(&self) {
        self.teardown();
        let mut state = self.lock();
        state.end_requested = true;
        if !state.flush_queued {
            close(&mut state);
        }
    }
}

/// The body ends (hyper writes the last chunk).
fn close(state: &mut State) {
    state.body = None;
    if let Some(ended) = state.ended.take() {
        let _ = ended.send(());
    }
}

/// `f` as a microtask.
fn after_microtask(f: impl FnOnce() + Send + 'static) {
    Promise::settled(Ok(Value::Undefined)).then(move |_| f());
}

/// Nest's `map()`: a primitive is `{ data: value }`; `data` that is neither nil nor a
/// string is serialized as JSON (on a copy of the fields).
fn message_of(value: Value) -> Result<Value, Thrown> {
    let event = match &value {
        Value::Object(_) | Value::Array(_) => value,
        other => Value::object(vec![("data", other.clone())]),
    };
    let field = |name: &str| event.get(&JsString::from(name)).unwrap_or(Value::Undefined);
    let data = field("data");
    // Before core 12.1.3 the stream serializes `data` itself (`toDataString()`).
    if data.is_nullish()
        || matches!(data, Value::String(_))
        || !crate::releases::get().sse_message_copy
    {
        return Ok(event);
    }
    let json = json::stringify(&data).map_err(Thrown::from)?;
    Ok(Value::object(vec![
        ("type", field("type")),
        ("id", field("id")),
        ("retry", field("retry")),
        ("comment", field("comment")),
        ("data", json.map_or(Value::Undefined, Value::String)),
    ]))
}

/// `formatMessage()` of the `SseStream`.
fn format_message(
    kind: &Value,
    id: &Value,
    retry: &Value,
    comment: &Value,
    data: &Value,
) -> Result<String, Thrown> {
    let sanitize = |value: &Value| -> Result<String, Thrown> {
        let text = value
            .to_js_string()
            .map_err(Thrown::from)?
            .to_string_lossy();
        Ok(text.replace(['\r', '\n'], ""))
    };
    let mut text = String::new();
    if kind.truthy() {
        text += &format!("event: {}\n", sanitize(kind)?);
    }
    if !id.is_nullish() {
        text += &format!("id: {}\n", sanitize(id)?);
    }
    if !retry.is_nullish() {
        text += &format!("retry: {}\n", sanitize(retry)?);
    }
    if !comment.is_nullish() {
        text += &lines(comment, ": ")?;
    }
    if !data.is_nullish() {
        // `toDataString()`: an object (or array) as its JSON.
        let json = match data {
            Value::Object(_) | Value::Array(_) => json::stringify(data)
                .map_err(Thrown::from)?
                .map_or(Value::Undefined, Value::String),
            other => other.clone(),
        };
        text += &lines(&json, "data: ")?;
    }
    text.push('\n');
    Ok(text)
}

/// `serializeSseLines()`: each line of `value` (split at `\r\n`, `\r` or `\n`) after
/// `prefix`. A value that is no string has no `split()`.
fn lines(value: &Value, prefix: &str) -> Result<String, Thrown> {
    // `value.split(...)` of a number or boolean throws a TypeError, which Nest writes as
    // an `error` event (12.1.3 and later) or which stalls the stream (before).
    let Value::String(text) = value else {
        return Err(Thrown::unsupported(
            "an event's `comment` or `data` that is no string or object".to_owned(),
        ));
    };
    let text = text.to_string_lossy();
    let mut out = String::new();
    let mut rest = text.as_str();
    loop {
        match rest.find(['\r', '\n']) {
            Some(at) => {
                out += prefix;
                out += &rest[..at];
                out.push('\n');
                let skip = if rest[at..].starts_with("\r\n") { 2 } else { 1 };
                rest = &rest[at + skip..];
            }
            None => {
                out += prefix;
                out += rest;
                out.push('\n');
                return Ok(out);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_split_at_every_line_break() {
        let text = |s: &str| lines(&Value::str(s), "data: ").unwrap();
        assert_eq!(
            text("l1\nl2\r\nl3\rl4"),
            "data: l1\ndata: l2\ndata: l3\ndata: l4\n"
        );
        assert_eq!(text(""), "data: \n");
        assert_eq!(text("a\n"), "data: a\ndata: \n");
        assert_eq!(text("\r\r\n"), "data: \ndata: \ndata: \n");
    }

    /// Nothing holds a stream once it ended, whoever ended it: the request it answers
    /// goes with it.
    #[test]
    fn an_ended_stream_is_dropped() {
        use crate::js::rx::{Source, source};
        let failed = || Err(Thrown::builtin(404, "Not Found", &[]));
        let ends: [(&str, &str, Settled, bool); 5] = [
            (
                "completes",
                "GET",
                Ok(source(Source::Of(vec![Value::Null]))),
                false,
            ),
            (
                "completes later",
                "GET",
                Ok(source(Source::Timer(5.0))),
                false,
            ),
            (
                "client gone",
                "GET",
                Ok(source(Source::Interval(5.0))),
                true,
            ),
            ("head", "HEAD", Ok(source(Source::Interval(5.0))), false),
            ("error answer", "GET", failed(), false),
        ];
        for (name, method, settled, leaves) in ends {
            let head = RequestHead {
                method: method.to_owned(),
                original_url: "/".to_owned(),
                headers: Vec::new(),
                remote_address: None,
                absolute: None,
            };
            let input = Arc::new(Request::new(head.clone(), Vec::new(), Value::Undefined));
            let held = Arc::downgrade(&input);
            let (reply, streamed) = oneshot::channel();
            {
                let _realm = crate::realm::enter();
                start(head, input, 200, Vec::new(), None, settled, reply);
                crate::js::run_microtasks();
            }
            let mut body = streamed.blocking_recv().unwrap().body;
            if leaves {
                body = None;
            }
            while body.as_mut().is_some_and(|b| b.blocking_recv().is_some()) {}
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
            while held.strong_count() > 0 {
                assert!(std::time::Instant::now() < deadline, "{name}: still held");
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        }
    }

    #[test]
    fn messages_are_formatted_like_nest() {
        let s = Value::str;
        assert_eq!(
            format_message(
                &s("t"),
                &s("x\ny"),
                &Value::Number(5.0),
                &Value::Undefined,
                &s("a")
            )
            .unwrap(),
            "event: t\nid: xy\nretry: 5\ndata: a\n\n"
        );
        assert_eq!(
            format_message(
                &s(""),
                &Value::Undefined,
                &Value::Null,
                &s("c\nd"),
                &Value::Undefined
            )
            .unwrap(),
            ": c\n: d\n\n"
        );
    }
}
