//! The part of RxJS that translated code uses here: the Observable of a Nest
//! interceptor's `next.handle()` with the `map` and `tap` operators, and (M20) the
//! Observables an `@Sse()` handler returns.
//!
//! Every Observable a translated interceptor can build emits exactly one value (the
//! route handler's result) or fails: `next.handle()` emits what the handler returns
//! (after awaiting it), and `map`/`tap` keep the number of values. So such an
//! Observable is a cold source whose subscription is a promise of that one value
//! ([`Observable::subscribe`]), and `lastValueFrom` is that promise. The frontend
//! only lets one be returned from `intercept()` (directly or through
//! `.pipe(map(...), tap(...))`), never printed, serialized or stored.
//!
//! What follows the specification of RxJS is the causal order: an interceptor's code
//! before `next.handle()` runs when its level of the chain is subscribed, the handler
//! (and its pipes) runs when the innermost level is, and the `map`/`tap` callbacks run
//! once the value arrives, innermost interceptor first. Where RxJS delivers a value
//! synchronously, this delivers it one microtask later; only code that races the
//! interceptors with other promises of the same request could tell (docs/architecture.md).
//!
//! The Observables of an `@Sse()` handler ([`Stream`]) emit any number of values:
//! `interval(ms)`, `timer(ms)`, `of(...values)`, `from(value)` and `EMPTY`, piped through
//! `map`, `filter`, `take` and `tap`. They are subscribed by Nest's event-stream response
//! only ([`crate::sse`]), and run as RxJS 7.8 runs them: `of`/`from` emit synchronously
//! while subscribing (`from` of a promise in a microtask of it), `interval`/`timer` from a `setInterval()` of the async scheduler
//! (one Node timer per subscription, [`super::timers::callback`]), each operator calls
//! its callback with the value and its own index, `take(n)` completes after its n-th
//! value (`take(0)` subscribes nothing), and an error or completion unsubscribes the
//! source (the timer is cleared).
//!
//! What `next.handle()` returns around the message handler of a gateway is a [`Stream`]
//! too ([`chain`], [`crate::gateway`]): the handler may return an Observable of many
//! values, and the order of the replies to several messages shows whether an operator
//! passes a value on at once, as RxJS does.

use std::{
    fmt,
    sync::{Arc, Mutex, PoisonError},
};

use super::{
    JsString, Value,
    promise::{Promise, Settled},
    syntax,
};
use crate::exception::Thrown;

type Subscribe = dyn Fn() -> Value + Send + Sync;
type Callback = dyn Fn(Value, Value) -> Result<Value, Thrown> + Send + Sync;

/// An Observable: a cold source of one value (an interceptor's) or a [`Stream`].
pub struct Observable {
    kind: Kind,
}

enum Kind {
    One(Arc<Subscribe>),
    Stream(Arc<Stream>),
}

impl fmt::Debug for Observable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Observable")
    }
}

impl Observable {
    /// `subscribe` is called on every subscription and returns a promise (or a value)
    /// of the one value the subscriber gets.
    pub fn value(subscribe: impl Fn() -> Value + Send + Sync + 'static) -> Value {
        Value::Observable(Arc::new(Observable {
            kind: Kind::One(Arc::new(subscribe)),
        }))
    }

    /// Subscribes: a promise of the value (`lastValueFrom`). A [`Stream`] is subscribed
    /// by Nest's event stream only (the frontend lets no other code hold one).
    pub fn subscribe(&self) -> Arc<Promise> {
        match &self.kind {
            Kind::One(subscribe) => super::promise::to_promise(subscribe()),
            Kind::Stream(_) => Promise::settled(Err(Thrown::unsupported(
                "an Observable of `interval()`, `of()`, ... anywhere but as what an `@Sse()` handler returns"
                    .to_owned(),
            ))),
        }
    }

    /// The [`Stream`] this is, if it is one.
    pub fn stream(&self) -> Option<&Arc<Stream>> {
        match &self.kind {
            Kind::Stream(stream) => Some(stream),
            Kind::One(_) => None,
        }
    }
}

/// An operator of `observable.pipe(...)`.
#[derive(Clone)]
pub struct Operator {
    kind: OperatorKind,
    callback: Option<Arc<Callback>>,
    count: f64,
}

#[derive(Clone, Copy, PartialEq)]
enum OperatorKind {
    Map,
    Tap,
    Filter,
    Take,
}

impl Operator {
    fn with(
        kind: OperatorKind,
        callback: impl Fn(Value, Value) -> Result<Value, Thrown> + Send + Sync + 'static,
    ) -> Operator {
        Operator {
            kind,
            callback: Some(Arc::new(callback)),
            count: 0.0,
        }
    }

    fn call(&self, value: Value, index: Value) -> Result<Value, Thrown> {
        (self.callback.as_ref().expect("an operator with a callback"))(value, index)
    }
}

/// `map(callback)`: the value becomes `callback(value, index)`.
pub fn map(
    callback: impl Fn(Value, Value) -> Result<Value, Thrown> + Send + Sync + 'static,
) -> Operator {
    Operator::with(OperatorKind::Map, callback)
}

/// `tap(callback)`: `callback(value)` runs for its side effects.
pub fn tap(
    callback: impl Fn(Value, Value) -> Result<Value, Thrown> + Send + Sync + 'static,
) -> Operator {
    Operator::with(OperatorKind::Tap, callback)
}

/// `filter(predicate)`: the values for which `predicate(value, index)` is truthy.
pub fn filter(
    callback: impl Fn(Value, Value) -> Result<Value, Thrown> + Send + Sync + 'static,
) -> Operator {
    Operator::with(OperatorKind::Filter, callback)
}

/// `take(count)`: the first values while `++seen <= count`, completing once `count <=
/// seen`; nothing at all (`EMPTY`) when `count <= 0`. `count` is what the argument is
/// as a number (RxJS compares it as it is).
pub fn take(count: &Value) -> Result<Operator, Thrown> {
    Ok(Operator {
        kind: OperatorKind::Take,
        callback: None,
        count: count.to_number()?,
    })
}

/// Where the values of a [`Stream`] come from.
pub enum Source {
    /// `timer(due, period)`: 0 after `due` ms, then 1, 2, ... every `period` ms, if there is
    /// one.
    Timer { due: Value, period: Value },
    /// `of(...values)`
    Of(Vec<Value>),
    /// `from()` of something with a `length`: its elements, read while emitting.
    Items(Value),
    /// `from()` of an iterable: what its iterator yields while emitting.
    Iterable(Value),
    /// `from(promise)`
    Promise(Arc<Promise>),
    /// `EMPTY`
    Empty,
    /// Values other code of the runtime gives to the subscription ([`chain`]).
    Chain(Arc<Feed>),
}

/// `interval(period)`
pub fn interval(period: Value) -> Result<Value, Thrown> {
    if period.date_value().is_some() {
        return Err(Thrown::unsupported("`interval()` of a `Date`".to_owned()));
    }
    let period = match period {
        Value::Undefined => Value::Number(0.0),
        other if other.to_number()? < 0.0 => Value::Number(0.0),
        other => other,
    };
    Ok(source(Source::Timer {
        due: period.clone(),
        period,
    }))
}

/// `timer(due)`
pub fn timer(due: Value) -> Value {
    source(Source::Timer {
        due: match due {
            Value::Undefined => Value::Number(0.0),
            other => other,
        },
        period: Value::Undefined,
    })
}

/// `from(value)`: RxJS's `innerFrom()`, which looks for an Observable, a `length`, a promise
/// and an iterator, in that order.
pub fn from(value: Value) -> Result<Value, Thrown> {
    let made = match &value {
        Value::Observable(_) => return Ok(value),
        Value::Promise(promise) => Source::Promise(Arc::clone(promise)),
        // (An empty string is falsy, so it is no array to RxJS, but an iterable.)
        Value::Array(_) | Value::String(_) => Source::Items(value),
        Value::Object(object) if object.borrow().function().is_some() => {
            return Err(Thrown::unsupported("`from()` of a function".to_owned()));
        }
        Value::Object(_) if matches!(super::get(&value, "length")?, Value::Number(_)) => {
            Source::Items(value)
        }
        Value::Object(object)
            if matches!(
                object.borrow().node(),
                Some(super::node::NodeObject::Params(_))
            ) =>
        {
            return Err(Thrown::unsupported(
                "`from()` of a `URLSearchParams`".to_owned(),
            ));
        }
        Value::Object(_) if syntax::iterable(&value, None).is_ok() => Source::Iterable(value),
        _ => return Err(invalid_stream(&value)),
    };
    Ok(source(made))
}

/// `createInvalidObservableTypeError(value)`
pub(crate) fn invalid_stream(value: &Value) -> Thrown {
    let what = match value {
        Value::Undefined | Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => {
            let text = value.to_js_string().unwrap_or_else(|_| JsString::from(""));
            format!("'{text}'")
        }
        _ => "an invalid object".to_owned(),
    };
    Thrown::exact_error(format!(
        "TypeError: You provided {what} where a stream was expected. You can provide an Observable, Promise, ReadableStream, Array, AsyncIterable, or Iterable."
    ))
}

/// The element at `index` of what has a `length`, while it has one there.
fn item(items: &Value, index: usize) -> Result<Option<Value>, Thrown> {
    match items {
        Value::Array(items) => return Ok(items.borrow().get(index).cloned()),
        Value::String(text) => {
            let unit = text.units().get(index);
            return Ok(unit.map(|&unit| Value::String(JsString::from_units(vec![unit]))));
        }
        _ => {}
    }
    if (index as f64) < super::get(items, "length")?.to_number()? {
        super::get(items, &index.to_string()).map(Some)
    } else {
        Ok(None)
    }
}

/// Starts a subscription of [`Source::Chain`]: gives it its values, now or later.
type Feed = dyn Fn(&Arc<Subscription>) + Send + Sync;

/// `new Observable(subscriber => ...)`: `feed` runs at each subscription.
pub(crate) fn chain(feed: impl Fn(&Arc<Subscription>) + Send + Sync + 'static) -> Value {
    source(Source::Chain(Arc::new(feed)))
}

/// The Observable of an `@Sse()` handler: a source and the operators piped to it.
pub struct Stream {
    source: Arc<Source>,
    operators: Vec<Operator>,
}

/// An Observable of what `source` gives.
pub fn source(source: Source) -> Value {
    Value::Observable(Arc::new(Observable {
        kind: Kind::Stream(Arc::new(Stream {
            source: Arc::new(source),
            operators: Vec::new(),
        })),
    }))
}

/// What a [`Stream`]'s subscriber gets.
pub trait Sink: Send + Sync {
    fn next(&self, value: Value);
    fn error(&self, thrown: Thrown);
    fn complete(&self);
}

/// A subscription to a [`Stream`]: closed once it errors, completes or is unsubscribed.
pub struct Subscription {
    stream: Arc<Stream>,
    sink: Arc<dyn Sink>,
    state: Mutex<SubscriptionState>,
}

struct SubscriptionState {
    closed: bool,
    /// The source's timer, while it runs.
    timer: Option<u64>,
    /// The subscription whose values a [`Source::Chain`] passes on ([`Subscription::follow`]).
    inner: Option<Arc<Subscription>>,
    /// Each operator's index (`map`, `filter`) or `seen` count (`take`).
    counts: Vec<f64>,
}

impl Stream {
    /// Subscribes `sink`: `of`/`from`/`EMPTY` emit (and complete) before this returns,
    /// `interval`/`timer` start their timer.
    pub fn subscribe(self: &Arc<Self>, sink: Arc<dyn Sink>) -> Arc<Subscription> {
        let subscription = Arc::new(Subscription {
            stream: Arc::clone(self),
            sink,
            state: Mutex::new(SubscriptionState {
                closed: false,
                timer: None,
                inner: None,
                counts: vec![0.0; self.operators.len()],
            }),
        });
        // `take(count)` with `count <= 0` is `() => EMPTY`: what is before it is never
        // subscribed.
        if self
            .operators
            .iter()
            .any(|op| op.kind == OperatorKind::Take && op.count <= 0.0)
        {
            subscription.complete();
            return subscription;
        }
        match &*self.source {
            Source::Timer { due, period } => {
                if let Err(thrown) = subscription.start(due, period) {
                    subscription.fail(thrown);
                }
            }
            Source::Of(values) => {
                for value in values {
                    if subscription.closed() {
                        break;
                    }
                    subscription.emit(value.clone());
                }
                subscription.complete();
            }
            Source::Items(items) => {
                let mut index = 0;
                while !subscription.closed() {
                    match item(items, index) {
                        Ok(Some(value)) => subscription.emit(value),
                        Ok(None) => subscription.complete(),
                        Err(thrown) => subscription.fail(thrown),
                    }
                    index += 1;
                }
            }
            Source::Iterable(iterable) => match syntax::iterable(iterable, None) {
                Ok(iterator) => {
                    while !subscription.closed() {
                        match super::collections::step(&iterator) {
                            Some(value) => subscription.emit(value),
                            None => subscription.complete(),
                        }
                    }
                }
                Err(error) => subscription.fail(error.into()),
            },
            Source::Promise(promise) => {
                let subscription = Arc::clone(&subscription);
                promise.then(move |settled| match settled {
                    Ok(value) => {
                        subscription.emit(value);
                        subscription.complete();
                    }
                    Err(thrown) => subscription.fail(thrown),
                });
            }
            Source::Empty => subscription.complete(),
            Source::Chain(feed) => feed(&subscription),
        }
        subscription
    }
}

impl Subscription {
    /// What `timer(due, period)` does when it is subscribed: a `setInterval()` of the async
    /// scheduler, which it leaves after the first value unless `0 <= period`.
    fn start(self: &Arc<Self>, due: &Value, period: &Value) -> Result<(), Thrown> {
        let repeat = !period.is_nullish() && period.to_number()? >= 0.0;
        let due = match due.date_value() {
            Some(at) if !at.is_nan() => Value::Number(at - super::date::now()),
            _ => due.clone(),
        };
        let due = if due.to_number()? < 0.0 {
            Value::Number(0.0)
        } else {
            due
        };
        let after = super::timers::timeout_after(&due)?;
        let weak = Arc::downgrade(self);
        let next = Mutex::new(0.0);
        let id = super::timers::callback(
            after,
            repeat,
            false,
            Arc::new(move || {
                let Some(subscription) = weak.upgrade() else {
                    return;
                };
                let n = {
                    let mut next = next.lock().unwrap_or_else(PoisonError::into_inner);
                    let n = *next;
                    *next += 1.0;
                    n
                };
                subscription.emit(Value::Number(n));
                if !repeat {
                    subscription.complete();
                }
            }),
        );
        let mut state = self.lock();
        if state.closed {
            super::timers::cancel(id);
        } else {
            state.timer = Some(id);
        }
        Ok(())
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, SubscriptionState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn closed(&self) -> bool {
        self.lock().closed
    }

    /// Closes it: no value, error or completion reaches the sink any more, and the
    /// source's timer is cleared. Whether it was open.
    fn close(&self) -> bool {
        let mut state = self.lock();
        if state.closed {
            return false;
        }
        state.closed = true;
        if let Some(id) = state.timer.take() {
            super::timers::cancel(id);
        }
        let inner = state.inner.take();
        drop(state);
        if let Some(inner) = inner {
            inner.unsubscribe();
        }
        true
    }

    /// `subscription.unsubscribe()`
    pub fn unsubscribe(&self) {
        self.close();
    }

    /// `observable.subscribe(subscriber)`: what `observable` emits is emitted here, and it
    /// is unsubscribed with this one. A value that is no such Observable cannot be followed.
    pub(crate) fn follow(self: &Arc<Self>, observable: &Observable) {
        let Some(stream) = observable.stream() else {
            // (An interceptor's Observable of one value: only HTTP routes make those.)
            let outer = Arc::clone(self);
            observable.subscribe().then(move |settled| match settled {
                Ok(value) => {
                    outer.emit(value);
                    outer.complete();
                }
                Err(thrown) => outer.fail(thrown),
            });
            return;
        };
        let inner = stream.subscribe(Arc::new(Outer(Arc::clone(self))));
        self.adopt(inner);
    }

    /// Unsubscribes `inner` with this one.
    pub(crate) fn adopt(&self, inner: Arc<Subscription>) {
        if inner.closed() {
            return;
        }
        let mut state = self.lock();
        if state.closed {
            drop(state);
            inner.unsubscribe();
        } else {
            state.inner = Some(inner);
        }
    }

    pub(crate) fn complete(&self) {
        if self.close() {
            self.sink.complete();
        }
    }

    pub(crate) fn fail(&self, thrown: Thrown) {
        if self.close() {
            self.sink.error(thrown);
        }
    }

    /// A value from the source, through the operators to the sink.
    pub(crate) fn emit(&self, value: Value) {
        if self.closed() {
            return;
        }
        let mut value = value;
        // A `take` that has its last value completes once the value went on (through
        // the operators after it, which may still drop it).
        let mut complete_after = false;
        for (at, operator) in self.stream.operators.iter().enumerate() {
            let count = |state: &mut SubscriptionState| {
                let n = state.counts[at];
                state.counts[at] += 1.0;
                n
            };
            let outcome = match operator.kind {
                OperatorKind::Map => {
                    let index = count(&mut self.lock());
                    operator.call(value, Value::Number(index)).map(Some)
                }
                OperatorKind::Tap => operator
                    .call(value.clone(), Value::Undefined)
                    .map(|_| Some(value)),
                OperatorKind::Filter => {
                    let index = count(&mut self.lock());
                    operator
                        .call(value.clone(), Value::Number(index))
                        .map(|keep| keep.truthy().then_some(value))
                }
                OperatorKind::Take => {
                    let seen = {
                        let mut state = self.lock();
                        state.counts[at] += 1.0;
                        state.counts[at]
                    };
                    if seen <= operator.count {
                        complete_after |= operator.count <= seen;
                        Ok(Some(value))
                    } else {
                        Ok(None)
                    }
                }
            };
            match outcome {
                Ok(Some(next)) => value = next,
                Ok(None) => {
                    if complete_after {
                        self.complete();
                    }
                    return;
                }
                Err(thrown) => {
                    self.fail(thrown);
                    return;
                }
            }
        }
        if !self.closed() {
            self.stream_sink_next(value);
        }
        if complete_after {
            self.complete();
        }
    }

    fn stream_sink_next(&self, value: Value) {
        self.sink.next(value);
    }
}

/// The sink of a subscription that another one follows.
struct Outer(Arc<Subscription>);

impl Sink for Outer {
    fn next(&self, value: Value) {
        self.0.emit(value);
    }

    fn error(&self, thrown: Thrown) {
        self.0.fail(thrown);
    }

    fn complete(&self) {
        self.0.complete();
    }
}

/// `source.pipe(...operators)`. `callee` is the source text of `source.pipe`, for the
/// `TypeError` when `source` is not an Observable.
pub fn pipe(source: &Value, callee: &str, operators: Vec<Operator>) -> Result<Value, Thrown> {
    let Value::Observable(source) = source else {
        return Err(super::TypeError(format!("{callee} is not a function")).into());
    };
    if let Kind::Stream(stream) = &source.kind {
        return Ok(Value::Observable(Arc::new(Observable {
            kind: Kind::Stream(Arc::new(Stream {
                source: Arc::clone(&stream.source),
                operators: stream.operators.iter().cloned().chain(operators).collect(),
            })),
        })));
    }
    if operators
        .iter()
        .any(|op| !matches!(op.kind, OperatorKind::Map | OperatorKind::Tap))
    {
        return Err(Thrown::unsupported(
            "`filter()` or `take()` in an interceptor".to_owned(),
        ));
    }
    let source = Arc::clone(source);
    let operators: Arc<Vec<Operator>> = Arc::new(operators);
    Ok(Observable::value(move || {
        let mut promise = source.subscribe();
        for operator in operators.iter() {
            let operator = operator.clone();
            promise = then(&promise, move |value| match operator.kind {
                OperatorKind::Tap => {
                    operator.call(value.clone(), Value::Undefined)?;
                    Ok(value)
                }
                _ => operator.call(value, Value::Number(0.0)),
            });
        }
        Value::Promise(promise)
    }))
}

/// A promise of `f(value)` once `promise` fulfills; a rejection passes through. The
/// result is not adopted when it is a promise: an operator emits what it returns.
pub fn then(
    promise: &Arc<Promise>,
    f: impl FnOnce(Value) -> Result<Value, Thrown> + Send + 'static,
) -> Arc<Promise> {
    let next = Promise::pending();
    let settle = Arc::clone(&next);
    promise.then(move |settled: Settled| settle.settle(settled.and_then(f)));
    next
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::js::{json, push};

    #[test]
    fn map_and_tap_run_in_order_once_the_value_arrives() {
        let _realm = crate::realm::enter();
        let log = Value::array(vec![]);
        let source = {
            let log = log.clone();
            Observable::value(move || {
                push(&log, "log.push", vec![Value::str("subscribed")]).unwrap();
                crate::js::promise_resolve(Value::Number(2.0))
            })
        };
        let l = log.clone();
        let piped = pipe(
            &source,
            "next.handle().pipe",
            vec![
                map(|v, _| Ok(Value::object(vec![("data", v)]))),
                tap(move |v, _| {
                    push(&l, "log.push", vec![v])?;
                    Ok(Value::Undefined)
                }),
            ],
        )
        .unwrap();
        let Value::Observable(piped) = piped else {
            panic!()
        };
        let result = piped.subscribe();
        crate::js::run_microtasks();
        let out = |v: &Value| json::stringify(v).unwrap().unwrap().to_string_lossy();
        assert_eq!(out(&result.result().unwrap().unwrap()), r#"{"data":2}"#);
        assert_eq!(out(&log), r#"["subscribed",{"data":2}]"#);
    }

    #[test]
    fn errors_skip_the_operators() {
        let _realm = crate::realm::enter();
        let source = Observable::value(|| {
            Value::Promise(Promise::settled(Err(Thrown::builtin(
                403,
                "Forbidden",
                &[],
            ))))
        });
        let piped = pipe(&source, "x.pipe", vec![map(|_, _| panic!("not called"))]).unwrap();
        let Value::Observable(piped) = piped else {
            panic!()
        };
        let result = piped.subscribe();
        crate::js::run_microtasks();
        assert!(result.result().unwrap().is_err());
        assert!(pipe(&Value::Null, "x.pipe", vec![]).is_err());
    }
}
