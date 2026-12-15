//! `@nestjs/event-emitter` 12.0.3 on eventemitter2 6.4.9: the `EventEmitter2` that
//! `EventEmitterModule.forRoot()` provides, and the loader that subscribes the
//! `@OnEvent()` methods of the application.
//!
//! **The emitter** ([`EventEmitter`]) is eventemitter2 without wildcards: listeners by
//! event name, in the order they were added (`prependListener` puts one first).
//! `emit(event, ...args)` calls each listener of the event synchronously with `args`,
//! in that order (on a copy of the list), and returns whether there was one; with
//! none for `'error'` it throws eventemitter2's `Error: Uncaught, unspecified 'error'
//! event.` (`emitAsync` rejects with that message as a plain string instead).
//! `emitAsync(event, ...args)` calls them the same way and returns
//! `Promise.all` of what they returned.
//!
//! **The listeners** are what `EventSubscribersLoader.onApplicationBootstrap()` adds
//! ([`Loader::bootstrap`]): it walks every provider, then every controller, in
//! `DiscoveryService` order ([`crate::di::discovered`]), each instance's methods in
//! declaration order and each method's `@OnEvent()`s bottom to top, then registers
//! the prepended ones (ascending priority, each prepended) and then the others
//! (descending priority), ties in discovery order. Each listener is Nest's wrapper,
//! an async function: `try { return await instance[method](...args) } catch (e) {
//! logger.error(e.message, e.stack) }`. So a listener that throws does not stop the
//! others or the emitting code; the error is logged on stderr, by the same `Logger`
//! code as the application's own `logger.error(e.message, e.stack)`: `ERROR [Event]
//! <message>`, then the stack without V8's frames. Where the error's text is not
//! reproduced (a `TypeError` V8 raises), that line is not written: the binary writes a
//! line of its own saying so instead (docs/diagnostics.md#known-differences). Listeners are added at
//! bootstrap, so an event emitted from an `onModuleInit` hook reaches none, and they
//! are removed in `onApplicationShutdown`.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crate::{
    Outcome,
    di::{self, Injected, Instance},
    exception::{CaughtRead, Thrown},
    js::{self, JsString, TypeError, Value},
    log::{self, Level},
};

/// One `@OnEvent(event, options)` of a method of an application class, as the build
/// read it.
#[derive(Clone, Copy, Debug)]
pub struct Listen {
    /// The class (graph index) whose method it is.
    pub class: usize,
    /// The method's name.
    pub method: &'static str,
    pub event: &'static str,
    /// `options.priority` (0 without it).
    pub priority: f64,
    /// `options.prependListener`
    pub prepend: bool,
}

#[derive(Clone)]
struct Listener {
    instance: Injected,
    method: &'static str,
}

/// An `EventEmitter2` (eventemitter2's `_events`, without wildcards).
pub struct EventEmitter {
    events: Mutex<Vec<(Vec<u16>, Vec<Listener>)>>,
}

impl EventEmitter {
    /// `new EventEmitter2(options)`
    pub fn construct(_: &[Injected]) -> Result<Instance, Thrown> {
        Ok(Arc::new(EventEmitter {
            events: Mutex::new(Vec::new()),
        }))
    }

    fn events(&self) -> MutexGuard<'_, Vec<(Vec<u16>, Vec<Listener>)>> {
        self.events.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// `_on(event, listener, prepend)`
    fn add(&self, event: &str, listener: Listener, prepend: bool) {
        let key = JsString::from(event).units().to_vec();
        let mut events = self.events();
        match events.iter_mut().find(|(name, _)| *name == key) {
            Some((_, listeners)) if prepend => listeners.insert(0, listener),
            Some((_, listeners)) => listeners.push(listener),
            None => events.push((key, vec![listener])),
        }
    }

    /// `removeAllListeners()`
    fn remove_all(&self) {
        self.events().clear();
    }

    /// The listeners of `event` (a copy: one added while they run is not called).
    fn listeners(&self, event: &Value) -> Result<Vec<Listener>, TypeError> {
        // `this._events[type]`: the property key of `type`.
        let key = event.to_js_string()?.units().to_vec();
        Ok(self
            .events()
            .iter()
            .find(|(name, _)| *name == key)
            .map(|(_, listeners)| listeners.clone())
            .unwrap_or_default())
    }

    /// `emit(event, ...args)`
    pub fn emit(&self, mut args: Vec<Value>) -> Outcome {
        let event = if args.is_empty() {
            Value::Undefined
        } else {
            args.remove(0)
        };
        let listeners = self.listeners(&event)?;
        if listeners.is_empty() {
            if event.strict_equals(&Value::str("error")) {
                return Err(unhandled_error(&args)?);
            }
            return Ok(Value::Bool(false));
        }
        for listener in listeners {
            call(listener, args.clone());
        }
        Ok(Value::Bool(true))
    }

    /// `emitAsync(event, ...args)`
    pub fn emit_async(&self, mut args: Vec<Value>) -> Outcome {
        let event = if args.is_empty() {
            Value::Undefined
        } else {
            args.remove(0)
        };
        let listeners = self.listeners(&event)?;
        if listeners.is_empty() && event.strict_equals(&Value::str("error")) {
            return Ok(Value::Promise(js::promise::Promise::settled(Err(
                unhandled_rejection(&args)?,
            ))));
        }
        let results = listeners
            .into_iter()
            .map(|listener| call(listener, args.clone()))
            .collect();
        Ok(js::promise_all(&Value::array(results)))
    }

    /// The emitter's methods by name, for `this.eventEmitter.emit(...)` in translated
    /// code.
    pub fn dispatch(instance: &Instance, method: &str, args: Vec<Value>) -> Option<Outcome> {
        let this = di::cast::<EventEmitter>(instance);
        match method {
            "emit" => Some(this.emit(args)),
            "emitAsync" => Some(this.emit_async(args)),
            _ => None,
        }
    }
}

/// What eventemitter2 throws for an `'error'` event nobody listens to: the payload if
/// it is an `Error`, else `new Error("Uncaught, unspecified 'error' event.")` (its
/// source's message, so exact). Nest answers both with a 500. An object payload (which
/// could be an `HttpException`) is not reproduced.
fn unhandled_error(args: &[Value]) -> Result<Thrown, Thrown> {
    check_payload(args)?;
    Ok(Thrown::exact_error(format!("Error: {UNHANDLED}")))
}

/// What `emitAsync` rejects with for an `'error'` event nobody listens to: the payload
/// if it is an `Error`, else `Promise.reject("Uncaught, unspecified 'error' event.")`,
/// a plain string and no `Error`.
fn unhandled_rejection(args: &[Value]) -> Result<Thrown, Thrown> {
    check_payload(args)?;
    Ok(Thrown::String(JsString::from(UNHANDLED)))
}

/// eventemitter2's message for an unhandled `'error'` event.
const UNHANDLED: &str = "Uncaught, unspecified 'error' event.";

fn check_payload(args: &[Value]) -> Result<(), Thrown> {
    if args.first().is_some_and(Value::is_object) {
        return Err(Thrown::unsupported(
            "`emit('error', object)` without an 'error' listener".to_owned(),
        ));
    }
    Ok(())
}

/// Nest's listener: `(...args) => this.wrapFunctionInTryCatchBlocks(instance, method,
/// args, options)`, an async function that logs what the method throws.
fn call(listener: Listener, args: Vec<Value>) -> Value {
    js::async_fn(async move {
        let callee = format!("instance.{}", listener.method);
        let outcome = match di::call(&listener.instance, listener.method, &callee, args) {
            Ok(value) => js::await_value(value).await,
            Err(thrown) => Err(thrown),
        };
        match outcome {
            Ok(value) => Ok(value),
            Err(thrown) => {
                log_error(listener.method, thrown);
                Ok(Value::Undefined)
            }
        }
    })
}

/// `this.logger.error(error.message, error.stack)` of `Logger('Event')`, through
/// [`log::call`] as the application's own line: refused (and said so on a line of the
/// binary's own) where the error's text is not reproduced.
fn log_error(method: &str, thrown: Thrown) {
    let thrown = Arc::new(thrown);
    let args = match &*thrown {
        // A string has no `message` and no `stack`: `logger.error(undefined, undefined)`.
        Thrown::String(_) => Ok(vec![Value::Undefined, Value::Undefined]),
        _ => thrown
            .read(CaughtRead::Message)
            .and_then(|message| Ok(vec![message, thrown.read(CaughtRead::Stack)?])),
    };
    let logged =
        args.and_then(|args| log::call(Level::Error, Some(&Value::str("Event")), false, args));
    if logged.is_ok() {
        return;
    }
    match &*thrown {
        Thrown::Error(error) if !error.is_exact() => eprintln!(
            "nest-ultrafast: the @OnEvent listener `{method}` threw an error whose text nest-ultrafast does not reproduce, so Nest's `ERROR [Event]` line of it is not written (the runtime's own wording: `{}`)",
            error.text()
        ),
        other => eprintln!(
            "nest-ultrafast: the @OnEvent listener `{method}` stopped: {}",
            other.report()
        ),
    }
}

/// `EventSubscribersLoader`, with the `EventEmitter2` of its module.
pub struct Loader {
    emitter: Injected,
}

impl Loader {
    /// `new EventSubscribersLoader(..., eventEmitter, ...)`
    pub fn construct(deps: &[Injected]) -> Result<Instance, Thrown> {
        Ok(Arc::new(Loader {
            emitter: deps[0].clone(),
        }))
    }

    fn emitter(&self) -> Result<Arc<EventEmitter>, Thrown> {
        match &self.emitter {
            Injected::Object { instance, .. } => Arc::clone(instance)
                .downcast::<EventEmitter>()
                .map_err(|_| {
                    Thrown::unsupported("an `EventEmitter2` other than the module's".to_owned())
                }),
            Injected::Value(_) => Err(Thrown::unsupported(
                "an `EventEmitter2` other than the module's".to_owned(),
            )),
        }
    }

    /// `onApplicationBootstrap()`: `loadEventListeners()` with the listeners the build
    /// found.
    pub fn bootstrap(instance: &Instance, listens: &[Listen]) -> Result<Value, Thrown> {
        let emitter = di::cast::<Loader>(instance).emitter()?;
        // `subscribeToEventIfListener` for every method of every instance.
        let mut subscriptions: Vec<(Listen, Injected, usize)> = Vec::new();
        for (class, injected) in di::discovered() {
            for listen in listens.iter().filter(|l| l.class == class) {
                let order = subscriptions.len();
                subscriptions.push((*listen, injected.clone(), order));
            }
        }
        // `registerSubscriptions`
        let (mut prepended, mut appended): (Vec<_>, Vec<_>) = subscriptions
            .into_iter()
            .partition(|(listen, _, _)| listen.prepend);
        let compare = |a: f64, b: f64| a.partial_cmp(&b).unwrap_or(std::cmp::Ordering::Equal);
        prepended.sort_by(|l, r| compare(l.0.priority, r.0.priority).then(l.2.cmp(&r.2)));
        appended.sort_by(|l, r| compare(r.0.priority, l.0.priority).then(l.2.cmp(&r.2)));
        for (listen, instance, _) in prepended {
            emitter.add(
                listen.event,
                Listener {
                    instance,
                    method: listen.method,
                },
                true,
            );
        }
        for (listen, instance, _) in appended {
            emitter.add(
                listen.event,
                Listener {
                    instance,
                    method: listen.method,
                },
                false,
            );
        }
        Ok(Value::Undefined)
    }

    /// `onApplicationShutdown()`: `removeAllListeners()`.
    pub fn shutdown(instance: &Instance) -> Result<Value, Thrown> {
        di::cast::<Loader>(instance).emitter()?.remove_all();
        Ok(Value::Undefined)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::js::{json, push};

    struct Recorder {
        log: Value,
        name: &'static str,
    }

    fn recorder(log: &Value, name: &'static str) -> Injected {
        fn dispatch(instance: &Instance, method: &str, args: Vec<Value>) -> Option<Outcome> {
            let this = di::cast::<Recorder>(instance);
            let entry = Value::str(&format!("{}.{method}({})", this.name, args.len()));
            match method {
                "fail" => Some(Err(Thrown::builtin(400, "Bad Request", &[]))),
                _ => Some(push(&this.log, "log.push", vec![entry]).map_err(Thrown::from)),
            }
        }
        Injected::Object {
            instance: Arc::new(Recorder {
                log: log.clone(),
                name,
            }),
            dispatch: Some(Arc::new(dispatch)),
        }
    }

    fn listener(log: &Value, name: &'static str, method: &'static str) -> Listener {
        Listener {
            instance: recorder(log, name),
            method,
        }
    }

    fn emitter() -> Arc<EventEmitter> {
        di::cast::<EventEmitter>(&EventEmitter::construct(&[]).unwrap())
    }

    #[test]
    fn emit_calls_the_listeners_in_order_and_a_throw_stops_none() {
        let _realm = crate::realm::enter();
        let log = Value::array(vec![]);
        let e = emitter();
        e.add("x", listener(&log, "a", "on"), false);
        e.add("x", listener(&log, "b", "fail"), false);
        e.add("x", listener(&log, "c", "on"), false);
        e.add("x", listener(&log, "first", "on"), true);
        let sent = e
            .emit(vec![
                Value::str("x"),
                Value::Number(1.0),
                Value::Number(2.0),
            ])
            .unwrap();
        assert!(sent.strict_equals(&Value::Bool(true)));
        let none = e.emit(vec![Value::str("y")]).unwrap();
        assert!(none.strict_equals(&Value::Bool(false)));
        assert!(e.emit(vec![Value::str("error")]).is_err());
        js::run_microtasks();
        assert_eq!(
            json::stringify(&log).unwrap().unwrap().to_string_lossy(),
            r#"["first.on(2)","a.on(2)","c.on(2)"]"#
        );
    }

    #[test]
    fn an_unhandled_error_event_throws_an_error_and_rejects_with_a_string() {
        let _realm = crate::realm::enter();
        let e = emitter();
        let thrown = e.emit(vec![Value::str("error"), Value::str("boom")]);
        assert!(
            matches!(&thrown, Err(Thrown::Error(error)) if error.is_exact()
                && error.text() == "Error: Uncaught, unspecified 'error' event.")
        );
        let Value::Promise(rejected) = e.emit_async(vec![Value::str("error")]).unwrap() else {
            panic!()
        };
        assert!(matches!(rejected.result(), Some(Err(Thrown::String(text)))
                if text.to_string_lossy() == "Uncaught, unspecified 'error' event."));
    }

    #[test]
    fn emit_async_resolves_to_what_the_listeners_returned() {
        let _realm = crate::realm::enter();
        let log = Value::array(vec![]);
        let e = emitter();
        e.add("x", listener(&log, "a", "on"), false);
        e.add("x", listener(&log, "b", "fail"), false);
        let Value::Promise(all) = e.emit_async(vec![Value::str("x")]).unwrap() else {
            panic!()
        };
        js::run_microtasks();
        // `push` returns the new length; the failing listener's error is logged.
        assert_eq!(
            json::stringify(&all.result().unwrap().unwrap())
                .unwrap()
                .unwrap()
                .to_string_lossy(),
            "[1,null]"
        );
    }
}
