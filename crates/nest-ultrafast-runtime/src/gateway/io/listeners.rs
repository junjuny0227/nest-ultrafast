//! The listeners an application adds to a client of Socket.IO (`client.on()`): as
//! [`crate::ws`] has them, with events of any name.

use std::sync::{Arc, Mutex};

use crate::{
    js::{self, Function, JsString, Value, promise, timers},
    pipeline::lock,
};

/// `defaultMaxListeners`
const MAX_LISTENERS: usize = 10;

#[derive(Clone)]
struct Own {
    event: JsString,
    function: Function,
    /// What tells the function from others when it is removed; `undefined` when nothing else
    /// has it.
    key: Value,
    once: bool,
    when: When,
    id: u64,
}

/// When a listener was added, which is where it stands among Nest's own.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum When {
    /// In a middleware: in front of all.
    Admission,
    /// In `handleConnection()`: behind the first gateway's of `disconnect`.
    Connection,
    /// When Nest had bound its handlers.
    Later,
}

#[derive(Default)]
struct State {
    all: Vec<Own>,
    added: u64,
    /// The events Node warned about.
    warned: Vec<JsString>,
}

impl State {
    /// The event has `count` listeners now.
    fn count(&mut self, event: &JsString, count: usize) {
        if count > MAX_LISTENERS && !self.warned.contains(event) {
            self.warned.push(event.clone());
            let text = format!(
                "Possible EventEmitter memory leak detected. {count} {event} listeners added to [Socket]. MaxListeners is {MAX_LISTENERS}. Use emitter.setMaxListeners() to increase limit"
            );
            js::next_tick(move || timers::emit_warning("MaxListenersExceededWarning", &text));
        }
    }
}

#[derive(Default)]
pub(super) struct Listeners(Mutex<State>);

/// Those an event finds: one added meanwhile does not hear of it, and one removed does.
pub(super) struct Heard {
    listeners: Arc<Listeners>,
    waiting: Vec<Own>,
    args: Vec<Value>,
}

impl Listeners {
    /// `client.on()` and `client.once()`; `others`: how many Nest and socket.io have of the
    /// event.
    pub(super) fn add(
        &self,
        event: JsString,
        function: Function,
        key: Value,
        once: bool,
        when: When,
        others: usize,
    ) {
        let mut state = lock(&self.0);
        state.added += 1;
        let id = state.added;
        let count = 1 + others + state.all.iter().filter(|own| own.event == event).count();
        state.count(&event, count);
        state.all.push(Own {
            event,
            function,
            key,
            once,
            when,
            id,
        });
    }

    /// Nest added its own behind those of the application: it has `others` of an event.
    pub(super) fn joined(&self, others: impl Fn(&JsString) -> usize) {
        let mut state = lock(&self.0);
        let events: Vec<JsString> = state.all.iter().map(|own| own.event.clone()).collect();
        for event in &events {
            let own = events.iter().filter(|other| *other == event).count();
            // One by one: it warns at the first above the limit.
            state.count(event, (own + others(event)).min(MAX_LISTENERS + 1));
        }
    }

    /// `client.off()`: the last one added with the function `key` stands for.
    pub(super) fn remove(&self, event: &JsString, key: &Value) {
        let mut state = lock(&self.0);
        let same = |own: &Own| {
            own.event == *event && !key.is_nullish() && js::strict_equals(&own.key, key)
        };
        if let Some(at) = state.all.iter().rposition(same) {
            state.all.remove(at);
        }
    }

    /// Who hears `event`, or `None` for nobody; `args`: what it comes with.
    pub(super) fn hear(
        self: &Arc<Self>,
        event: &JsString,
        args: impl FnOnce() -> Vec<Value>,
    ) -> Option<Heard> {
        let state = lock(&self.0);
        let of = state.all.iter().filter(|own| own.event == *event);
        let waiting = of.cloned().collect::<Vec<_>>();
        drop(state);
        (!waiting.is_empty()).then(|| Heard {
            listeners: Arc::clone(self),
            waiting,
            args: args(),
        })
    }
}

impl Heard {
    /// Calls those added in a middleware.
    pub(super) fn first(&mut self) {
        self.until(When::Admission);
    }

    /// Calls those in front of Nest's own.
    pub(super) fn early(&mut self) {
        self.until(When::Connection);
    }

    /// Calls the rest.
    pub(super) fn late(mut self) {
        self.until(When::Later);
    }

    /// They are in the order they were added in.
    fn until(&mut self, last: When) {
        let count = self.waiting.partition_point(|own| own.when <= last);
        let now = self.waiting.drain(..count).collect();
        self.call(now);
    }

    fn call(&self, listeners: Vec<Own>) {
        for own in listeners {
            if crate::boot::exiting().is_some() {
                return;
            }
            if own.once {
                lock(&self.listeners.0)
                    .all
                    .retain(|other| other.id != own.id);
            }
            // Nothing there catches what it throws.
            match own.function.call(self.args.clone()) {
                Ok(result) => promise::dropped(result),
                Err(thrown) => {
                    timers::uncaught_in("a listener of a `Socket` (socket.io)", thrown, false);
                }
            }
        }
    }
}
