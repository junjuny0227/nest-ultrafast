//! A request's body, as Node's `IncomingMessage` holds it: a stream that is read when, and
//! as far as, somebody asks for it.
//!
//! [`Payload`] is the only reader of a body. The adapters decide from the head whether they
//! want it and how much of it ([`Wanted`]); what nobody read when the answer goes out is
//! read and dropped ([`Payload::drop_rest`]), as Node does before the connection's next
//! request. So at most a parser's limit is in memory, and no answer waits for bytes that
//! do not change it.

use std::sync::{Arc, Mutex, PoisonError};

use bytes::{Bytes, BytesMut};
use http_body_util::BodyExt;
use hyper::body::{Body, Incoming};

use crate::wire::{Holder, Talk};

/// What a body parser asks for.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Wanted {
    /// The most bytes it takes (body-parser's limits are JavaScript numbers).
    pub(crate) limit: f64,
    /// Whether a body over the limit is read to its end before the answer (body-parser)
    /// or left where it is (Fastify).
    pub(crate) to_the_end: bool,
}

/// What it gets.
#[derive(Debug)]
pub(crate) enum Read {
    Whole(Bytes),
    TooLarge,
}

/// The body did not arrive whole, or the connection was refused: it ends with Node's own
/// answer. The service hands this to hyper, which ends the connection with it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Broken;

impl std::fmt::Display for Broken {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("the request broke off")
    }
}

impl std::error::Error for Broken {}

pub(crate) struct Payload {
    incoming: Incoming,
    /// What came while [`Payload::expected`] asked for the body.
    first: Option<Result<Bytes, Broken>>,
    talk: Arc<Talk>,
}

impl Payload {
    /// `None` for a request without a body.
    pub(crate) fn new(incoming: Incoming, talk: &Arc<Talk>) -> Option<Payload> {
        (!incoming.is_end_stream()).then(|| {
            talk.body(Holder::Unread);
            Payload {
                incoming,
                first: None,
                talk: Arc::clone(talk),
            }
        })
    }

    /// `Expect: 100-continue`: Node writes the `100 Continue` before anything looks at the
    /// request; hyper does once it is asked for the body.
    pub(crate) async fn expected(&mut self) {
        let mut asked = false;
        let frame = std::future::poll_fn(|cx| {
            let frame = std::pin::Pin::new(&mut self.incoming).poll_frame(cx);
            if frame.is_pending() && !std::mem::replace(&mut asked, true) {
                // hyper reads and writes when it comes back to the connection.
                cx.waker().wake_by_ref();
                return std::task::Poll::Pending;
            }
            std::task::Poll::Ready(frame)
        })
        .await;
        // It sends the `100 Continue` after this turn. A body that is broken already ends
        // the connection, which would forget it.
        let mut sent = false;
        std::future::poll_fn(|cx| {
            if std::mem::replace(&mut sent, true) {
                return std::task::Poll::Ready(());
            }
            cx.waker().wake_by_ref();
            std::task::Poll::Pending
        })
        .await;
        if let std::task::Poll::Ready(Some(frame)) = frame {
            self.first = match frame {
                Ok(frame) => frame.into_data().ok().map(Ok),
                Err(_) => Some(Err(Broken)),
            };
        }
    }

    /// The next bytes, `None` at the end.
    pub(crate) async fn next(&mut self) -> Result<Option<Bytes>, Broken> {
        self.talk.body(Holder::Reader);
        match self.first.take() {
            Some(Ok(first)) => return Ok(Some(first)),
            Some(Err(Broken)) => {
                self.first = Some(Err(Broken));
                return Err(Broken);
            }
            None => {}
        }
        loop {
            if self.incoming.is_end_stream() {
                return Ok(None);
            }
            match self.incoming.frame().await {
                None => return Ok(None),
                Some(Err(_)) => return Err(Broken),
                Some(Ok(frame)) => {
                    if let Ok(data) = frame.into_data() {
                        return Ok(Some(data));
                    }
                }
            }
        }
    }

    pub(crate) async fn read(&mut self, wanted: Wanted) -> Result<Read, Broken> {
        let over = |length: usize| length as f64 > wanted.limit;
        let Some(first) = self.next().await? else {
            return Ok(Read::Whole(Bytes::new()));
        };
        let mut size = first.len();
        let mut whole = BytesMut::new();
        // A body that came in one piece is not copied.
        let mut only = Some(first);
        while !over(size) {
            let Some(data) = self.next().await? else {
                return Ok(Read::Whole(only.unwrap_or_else(|| whole.freeze())));
            };
            if let Some(first) = only.take() {
                whole.extend_from_slice(&first);
            }
            size += data.len();
            if !over(size) {
                whole.extend_from_slice(&data);
            }
        }
        drop(whole);
        if wanted.to_the_end {
            self.drop_rest().await?;
        }
        Ok(Read::TooLarge)
    }

    /// Reads a body into memory as long as `more` wants it (asked each time what came has
    /// doubled), and drops the rest.
    pub(crate) async fn read_while(
        &mut self,
        mut more: impl FnMut(&[u8]) -> bool,
    ) -> Result<Bytes, Broken> {
        const FIRST_LOOK: usize = 1 << 20;
        let mut whole = BytesMut::new();
        let mut look = FIRST_LOOK;
        while let Some(data) = self.next().await? {
            whole.extend_from_slice(&data);
            if whole.len() >= look {
                if !more(&whole) {
                    self.drop_rest().await?;
                    return Ok(whole.freeze());
                }
                look = whole.len() * 2;
            }
        }
        Ok(whole.freeze())
    }

    /// Reads what is left of the body and keeps none of it.
    pub(crate) async fn drop_rest(&mut self) -> Result<(), Broken> {
        while self.next().await?.is_some() {}
        Ok(())
    }
}

impl Drop for Payload {
    fn drop(&mut self) {
        self.talk.body(Holder::Nobody);
    }
}

/// The body nobody has read yet, which a handler's interceptor (multer) may still take.
#[derive(Clone)]
pub(crate) struct Unread(Arc<Mutex<Option<Payload>>>);

impl Unread {
    pub(crate) fn new(payload: Payload) -> Unread {
        Unread(Arc::new(Mutex::new(Some(payload))))
    }

    pub(crate) fn take(&self) -> Option<Payload> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).take()
    }
}
