//! The part of RxJS that Nest interceptors use here: the Observable of
//! `next.handle()` and the `map` and `tap` operators.
//!
//! Every Observable a translated interceptor can build emits exactly one value (the
//! route handler's result) or fails: `next.handle()` emits what the handler returns
//! (after awaiting it), and `map`/`tap` keep the number of values. So an Observable
//! here is a cold source whose subscription is a promise of that one value
//! ([`Observable::subscribe`]), and `lastValueFrom` is that promise. The frontend
//! only lets an Observable be returned from `intercept()` (directly or through
//! `.pipe(map(...), tap(...))`), never printed, serialized or stored.
//!
//! What follows the specification of RxJS is the causal order: an interceptor's code
//! before `next.handle()` runs when its level of the chain is subscribed, the handler
//! (and its pipes) runs when the innermost level is, and the `map`/`tap` callbacks run
//! once the value arrives, innermost interceptor first. Where RxJS delivers a value
//! synchronously, this delivers it one microtask later; only code that races the
//! interceptors with other promises of the same request could tell (docs/architecture.md).

use std::{fmt, sync::Arc};

use super::{
    Value,
    promise::{Promise, Settled},
};
use crate::exception::Thrown;

type Subscribe = dyn Fn() -> Value + Send + Sync;
type Callback = dyn Fn(Value, Value) -> Result<Value, Thrown> + Send + Sync;

/// A cold Observable of one value.
pub struct Observable {
    subscribe: Arc<Subscribe>,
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
            subscribe: Arc::new(subscribe),
        }))
    }

    /// Subscribes: a promise of the value (`lastValueFrom`).
    pub fn subscribe(&self) -> Arc<Promise> {
        super::promise::to_promise((self.subscribe)())
    }
}

/// An operator of `observable.pipe(...)`.
pub struct Operator {
    kind: OperatorKind,
    callback: Arc<Callback>,
}

#[derive(Clone, Copy)]
enum OperatorKind {
    Map,
    Tap,
}

/// `map(callback)`: the value becomes `callback(value, 0)`.
pub fn map(
    callback: impl Fn(Value, Value) -> Result<Value, Thrown> + Send + Sync + 'static,
) -> Operator {
    Operator {
        kind: OperatorKind::Map,
        callback: Arc::new(callback),
    }
}

/// `tap(callback)`: `callback(value)` runs for its side effects.
pub fn tap(
    callback: impl Fn(Value, Value) -> Result<Value, Thrown> + Send + Sync + 'static,
) -> Operator {
    Operator {
        kind: OperatorKind::Tap,
        callback: Arc::new(callback),
    }
}

/// `source.pipe(...operators)`. `callee` is the source text of `source.pipe`, for the
/// `TypeError` when `source` is not an Observable.
pub fn pipe(source: &Value, callee: &str, operators: Vec<Operator>) -> Result<Value, Thrown> {
    let Value::Observable(source) = source else {
        return Err(super::TypeError(format!("{callee} is not a function")).into());
    };
    let source = Arc::clone(source);
    let operators: Arc<Vec<Operator>> = Arc::new(operators);
    Ok(Observable::value(move || {
        let mut promise = source.subscribe();
        for operator in operators.iter() {
            let (kind, callback) = (operator.kind, Arc::clone(&operator.callback));
            promise = then(&promise, move |value| match kind {
                OperatorKind::Map => callback(value, Value::Number(0.0)),
                OperatorKind::Tap => {
                    callback(value.clone(), Value::Undefined)?;
                    Ok(value)
                }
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
