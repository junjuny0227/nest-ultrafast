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
    /// Added when Nest had bound its handlers.
    late: bool,
    id: u64,
}

#[derive(Default)]
struct State {
    all: Vec<Own>,
    added: u64,
    /// The events Node warned about.
    warned: Vec<JsString>,
}

#[derive(Default)]
pub(super) struct Listeners(Mutex<State>);

/// Those an event finds: one added meanwhile does not hear of it, and one removed does.
pub(super) struct Heard {
    listeners: Arc<Listeners>,
    early: Vec<Own>,
    late: Vec<Own>,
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
        late: bool,
        others: usize,
    ) {
        let mut state = lock(&self.0);
        state.added += 1;
        let id = state.added;
        let count = 1 + others + state.all.iter().filter(|own| own.event == event).count();
        if count > MAX_LISTENERS && !state.warned.contains(&event) {
            state.warned.push(event.clone());
            timers::emit_warning(
                "MaxListenersExceededWarning",
                &format!(
                    "Possible EventEmitter memory leak detected. {count} {event} listeners added to [Socket]. MaxListeners is {MAX_LISTENERS}. Use emitter.setMaxListeners() to increase limit"
                ),
            );
        }
        state.all.push(Own {
            event,
            function,
            key,
            once,
            late,
            id,
        });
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
        let of = |late| {
            let state = lock(&self.0);
            let of = state.all.iter();
            of.filter(|own| own.event == *event && own.late == late)
                .cloned()
                .collect::<Vec<_>>()
        };
        let (early, late) = (of(false), of(true));
        (!early.is_empty() || !late.is_empty()).then(|| Heard {
            listeners: Arc::clone(self),
            early,
            late,
            args: args(),
        })
    }
}

impl Heard {
    /// Calls those in front of Nest's own.
    pub(super) fn early(&mut self) {
        let early = std::mem::take(&mut self.early);
        self.call(early);
    }

    /// Calls the rest.
    pub(super) fn late(mut self) {
        self.early();
        let late = std::mem::take(&mut self.late);
        self.call(late);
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
