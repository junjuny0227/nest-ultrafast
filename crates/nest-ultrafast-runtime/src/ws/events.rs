//! The listeners an application adds to a client (`client.on()`): Node's `EventEmitter` as far
//! as ws's `WebSocket` on a server shows it.
//!
//! What Nest does with an event is a listener too, and the order is observable. Nest adds its
//! own right behind `handleConnection()`, so a listener is [`Listener::late`] when it was
//! added after that.

use std::sync::{Arc, PoisonError, atomic::Ordering};

use crate::js::{Function, Value, promise, timers};

use super::Client;

/// The events of a client that is connected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum On {
    /// `(data: Buffer, isBinary)`
    Message,
    /// `(code, reason: Buffer)`
    Close,
    /// `(error)`
    Error,
    /// `(data: Buffer)`
    Ping,
    /// `(data: Buffer)`
    Pong,
}

impl On {
    pub fn named(name: &str) -> Option<On> {
        Some(match name {
            "message" => On::Message,
            "close" => On::Close,
            "error" => On::Error,
            "ping" => On::Ping,
            "pong" => On::Pong,
            _ => return None,
        })
    }

    fn name(self) -> &'static str {
        match self {
            On::Message => "message",
            On::Close => "close",
            On::Error => "error",
            On::Ping => "ping",
            On::Pong => "pong",
        }
    }
}

/// `client.on(event, function)`
#[derive(Clone)]
pub struct Listener {
    pub event: On,
    pub function: Function,
    /// What tells the function from others when it is removed; `undefined` when nothing else
    /// has it.
    pub key: Value,
    /// `client.once()`
    pub once: bool,
    late: bool,
    id: usize,
}

impl Listener {
    pub fn new(event: On, function: Function, key: Value, once: bool) -> Listener {
        Listener {
            event,
            function,
            key,
            once,
            late: false,
            id: 0,
        }
    }
}

#[derive(Default)]
pub(super) struct Listeners {
    all: Vec<Listener>,
    /// `handleConnection()` returned.
    bound: bool,
    added: usize,
    /// The events Node warned about.
    warned: Vec<On>,
}

/// The listeners an event finds: those added meanwhile do not hear of it, and those removed
/// do.
pub(super) struct Heard {
    early: Vec<Listener>,
    late: Vec<Listener>,
    args: Vec<Value>,
}

/// `defaultMaxListeners`
const MAX_LISTENERS: usize = 10;

impl Client {
    fn listeners(&self) -> std::sync::MutexGuard<'_, Listeners> {
        self.listeners
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// `client.on()` and `client.once()`
    pub fn listen(&self, listener: Listener) {
        let mut listeners = self.listeners();
        self.heard.store(true, Ordering::Relaxed);
        listeners.added += 1;
        let (id, late, event) = (listeners.added, listeners.bound, listener.event);
        listeners.all.push(Listener {
            late,
            id,
            ..listener
        });
        // Those of ws and of Nest count too, once they are there.
        let gateways = self.server().gateway.count();
        let others = match event {
            On::Message if late => gateways,
            On::Close if late => 1 + 2 * gateways,
            On::Close => 2,
            On::Error => 1,
            _ => 0,
        };
        let count = others + listeners.all.iter().filter(|l| l.event == event).count();
        if count > MAX_LISTENERS && !listeners.warned.contains(&event) {
            listeners.warned.push(event);
            timers::emit_warning(
                "MaxListenersExceededWarning",
                &format!(
                    "Possible EventEmitter memory leak detected. {count} {} listeners added to [WebSocket]. MaxListeners is {MAX_LISTENERS}. Use emitter.setMaxListeners() to increase limit",
                    event.name()
                ),
            );
        }
    }

    /// `client.off()`: the last one added with the function `key` stands for.
    pub fn unlisten(&self, event: On, key: &Value) {
        let mut listeners = self.listeners();
        let same = |l: &Listener| {
            l.event == event && !key.is_nullish() && crate::js::strict_equals(&l.key, key)
        };
        if let Some(at) = listeners.all.iter().rposition(same) {
            listeners.all.remove(at);
        }
    }

    /// Nest has added its listeners.
    pub(super) fn bound(&self) {
        self.listeners().bound = true;
    }

    /// Who hears `event`, or `None` for nobody; `args`: what it comes with.
    pub(super) fn hears(&self, event: On, args: impl FnOnce() -> Vec<Value>) -> Option<Heard> {
        if !self.heard.load(Ordering::Relaxed) {
            return None;
        }
        let listeners = self.listeners();
        let of = |late| {
            let of = listeners.all.iter();
            let of = of.filter(|l| l.event == event && l.late == late);
            of.cloned().collect::<Vec<_>>()
        };
        let (early, late) = (of(false), of(true));
        drop(listeners);
        if early.is_empty() && late.is_empty() {
            return None;
        }
        let args = args();
        Some(Heard { early, late, args })
    }
}

impl Heard {
    /// Calls those in front of Nest's own.
    pub(super) fn early(&mut self, client: &Arc<Client>) {
        let early = std::mem::take(&mut self.early);
        self.call(client, early);
    }

    /// Calls the rest.
    pub(super) fn late(mut self, client: &Arc<Client>) {
        self.early(client);
        let late = std::mem::take(&mut self.late);
        self.call(client, late);
    }

    fn call(&self, client: &Arc<Client>, listeners: Vec<Listener>) {
        for listener in listeners {
            if crate::boot::exiting().is_some() {
                return;
            }
            if listener.once {
                client.listeners().all.retain(|l| l.id != listener.id);
            }
            call(&listener.function, self.args.clone());
        }
    }
}

/// Calls a function that `ws` calls: nothing there catches what it throws.
pub(crate) fn call(function: &Function, args: Vec<Value>) {
    match function.call(args) {
        Ok(result) => promise::dropped(result),
        Err(thrown) => timers::uncaught_in("a listener of a `WebSocket`", thrown, false),
    }
}
