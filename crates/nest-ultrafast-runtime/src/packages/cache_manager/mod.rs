//! `@nestjs/cache-manager` 12.0.5 on cache-manager 7.2.9 and keyv 5.6.0:
//! `CacheModule.register()`'s in-memory cache and `CacheInterceptor`.
//!
//! **The cache** ([`Cache`], the `CACHE_MANAGER` provider) is what
//! `createCache({ ttl })` makes without stores: one Keyv instance whose store is a
//! `Map` and whose serializer is turned off, so an entry holds the value itself (an
//! object is cached by reference: changing it later changes what a hit returns).
//! `set(key, value, ttl)` uses `ttl ?? options.ttl`; Keyv turns a `ttl` of `0` into
//! none, and a number into `expires = Date.now() + ttl`; `get` deletes and misses an
//! entry once `Date.now() > expires`. Keys are strings (Keyv prefixes them with its
//! namespace, which does not change which keys are equal).
//!
//! **The interceptor** ([`interceptor`]) is `CacheInterceptor.intercept` with its
//! `trackBy`: the key is `@CacheKey()` of the handler, else, for a `GET` request only
//! (`allowedMethods`), `request.originalUrl` (path and query string, as sent: `/a?x=1`
//! and `/a?x=2` are two entries, `HEAD` is not cached). The TTL is `@CacheTTL()` of
//! the handler, else of the class, else the module's. It sets `X-Cache: HIT` or
//! `MISS` on the response, answers a hit with the cached value without running the
//! handler (or the pipes and inner interceptors), and on a miss stores what the inner
//! levels emit, in a `tap` whose promise nobody awaits. `null` and `undefined` count
//! as misses.
//!
//! cache-manager's and Keyv's own `await`s are reproduced as async functions of the
//! same nesting; they only matter inside one request, which nothing else interleaves
//! with.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use crate::{
    Outcome,
    di::{self, Injected, Instance},
    exception::Thrown,
    js::{self, Value, rx},
    pipeline::{self, ExecutionContext, Reflect, Target},
};

/// `CACHE_KEY_METADATA`, the key of `@CacheKey()`.
pub const CACHE_KEY_METADATA: &str = "cache_module:cache_key";
/// `CACHE_TTL_METADATA`, the key of `@CacheTTL()`.
pub const CACHE_TTL_METADATA: &str = "cache_module:cache_ttl";

struct Entry {
    value: Value,
    /// Milliseconds since the epoch, as `Date.now()`.
    expires: Option<f64>,
}

/// The cache of one `CacheModule.register()`: the `CACHE_MANAGER` provider.
pub struct Cache {
    /// `options.ttl`, in milliseconds.
    ttl: Option<f64>,
    entries: Mutex<HashMap<Vec<u16>, Entry>>,
}

fn now() -> f64 {
    match pipeline::date_now() {
        Value::Number(ms) => ms,
        _ => 0.0,
    }
}

impl Cache {
    /// `createCache({ ttl })` with the module's `ttl` option.
    pub fn construct(ttl: Option<f64>) -> Result<Instance, Thrown> {
        Ok(Arc::new(Cache {
            ttl,
            entries: Mutex::new(HashMap::new()),
        }))
    }

    fn entries(&self) -> MutexGuard<'_, HashMap<Vec<u16>, Entry>> {
        self.entries.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Keyv's `${namespace}:${key}`: the key as a string.
    fn key(key: &Value) -> Result<Vec<u16>, Thrown> {
        Ok(key.to_js_string()?.units().to_vec())
    }

    /// Keyv's `get` of one key, synchronously: the value, or `undefined` for a missing
    /// or expired entry (which is deleted).
    pub fn lookup(&self, key: &Value) -> Result<Value, Thrown> {
        let key = Cache::key(key)?;
        let mut entries = self.entries();
        let expired = match entries.get(&key) {
            None => return Ok(Value::Undefined),
            Some(entry) => entry.expires.is_some_and(|expires| now() > expires),
        };
        if expired {
            entries.remove(&key);
            return Ok(Value::Undefined);
        }
        Ok(entries[&key].value.clone())
    }

    /// Keyv's `set(key, value, ttl)` with cache-manager's `ttl ?? options.ttl`.
    fn store(&self, key: &Value, value: Value, ttl: &Value) -> Result<(), Thrown> {
        let ttl = match ttl {
            Value::Undefined | Value::Null => {
                self.ttl.map(Value::Number).unwrap_or(Value::Undefined)
            }
            other => other.clone(),
        };
        let expires = match ttl {
            // `data.ttl === 0` means no expiry; anything that is no number too.
            Value::Number(ms) if ms != 0.0 => Some(now() + ms),
            _ => None,
        };
        let key = Cache::key(key)?;
        self.entries().insert(key, Entry { value, expires });
        Ok(())
    }

    /// `cache.get(key)`: `async get(key)` of cache-manager around Keyv's `async get`.
    pub fn get(self: &Arc<Self>, key: Value) -> Value {
        let this = Arc::clone(self);
        js::async_fn(async move {
            let keyv = js::async_fn(async move {
                // `await store.get(keyPrefixed)` on the `Map`.
                let found = this.lookup(&key)?;
                js::await_value(Value::Undefined).await?;
                Ok(found)
            });
            js::await_value(keyv).await
        })
    }

    /// `cache.set(key, value, ttl)`: a promise of `value`.
    pub fn set(self: &Arc<Self>, key: Value, value: Value, ttl: Value) -> Value {
        let this = Arc::clone(self);
        // `set: async (key, value, ttl) => set(stores, key, value, ttl)`
        js::async_fn(async move {
            let inner = js::async_fn(async move {
                let keyv = {
                    let value = value.clone();
                    js::async_fn(async move {
                        // `await this.serializeData(...)`, then `await store.set(...)`.
                        js::await_value(Value::Undefined).await?;
                        this.store(&key, value, &ttl)?;
                        js::await_value(Value::Undefined).await?;
                        Ok(Value::Bool(true))
                    })
                };
                js::await_value(js::promise_all(&Value::array(vec![keyv]))).await?;
                Ok(value)
            });
            Ok(inner)
        })
    }

    /// `cache.del(key)`: a promise of `true`.
    pub fn del(self: &Arc<Self>, key: Value) -> Outcome {
        let key = Cache::key(&key)?;
        self.entries().remove(&key);
        Ok(js::async_fn(async move {
            js::await_value(Value::Undefined).await?;
            Ok(Value::Bool(true))
        }))
    }

    /// `cache.clear()`: a promise of `true`.
    pub fn clear(self: &Arc<Self>) -> Value {
        self.entries().clear();
        js::async_fn(async move {
            js::await_value(Value::Undefined).await?;
            Ok(Value::Bool(true))
        })
    }

    /// The cache's methods by name, for `this.cache.get(...)` in translated code.
    pub fn dispatch(instance: &Instance, method: &str, args: Vec<Value>) -> Option<Outcome> {
        let this = di::cast::<Cache>(instance);
        if let Err(refused) = super::refuse_functions(method, &args) {
            return Some(Err(refused));
        }
        let arg = |i| di::arg(&args, i);
        Some(match method {
            "get" => Ok(this.get(arg(0))),
            "set" => Ok(this.set(arg(0), arg(1), arg(2))),
            "del" => this.del(arg(0)),
            "clear" => Ok(this.clear()),
            _ => return None,
        })
    }
}

/// `CacheInterceptor`, with the `CACHE_MANAGER` of the module it is created in.
pub struct CacheInterceptor {
    cache_manager: Injected,
}

impl CacheInterceptor {
    /// `new CacheInterceptor(cacheManager, reflector)`
    pub fn construct(deps: &[Injected]) -> Result<Instance, Thrown> {
        Ok(Arc::new(CacheInterceptor {
            cache_manager: deps[0].clone(),
        }))
    }

    fn cache(&self) -> Result<Arc<Cache>, Thrown> {
        match &self.cache_manager {
            Injected::Object { instance, .. } => {
                Arc::clone(instance).downcast::<Cache>().map_err(|_| {
                    Thrown::unsupported(
                        "a `CACHE_MANAGER` other than `CacheModule`'s cache".to_owned(),
                    )
                })
            }
            Injected::Value(_) => Err(Thrown::unsupported(
                "a `CACHE_MANAGER` other than `CacheModule`'s cache".to_owned(),
            )),
        }
    }
}

/// `trackBy(context)`: `@CacheKey()` of the handler, else `request.originalUrl` of a
/// `GET` request, else `undefined`.
fn track_by(context: &ExecutionContext) -> Result<Value, Thrown> {
    let key = context.reflect(Reflect::Get, CACHE_KEY_METADATA, &[Target::Handler])?;
    if key.truthy() {
        return Ok(key);
    }
    let request = context.request();
    if !js::get(&request, "method")?.strict_equals(&Value::str("GET")) {
        return Ok(Value::Undefined);
    }
    js::get(&request, "originalUrl")
}

/// The interceptor of the container's `CacheInterceptor` instance.
pub fn interceptor(this: Arc<CacheInterceptor>) -> pipeline::Interceptor {
    pipeline::interceptor(move |context, next| {
        let (this, context) = (Arc::clone(&this), Arc::clone(context));
        // `async intercept(context, next)`
        Ok(js::async_fn(async move {
            let key = js::await_value(track_by(&context)?).await?;
            let mut ttl = context.reflect(Reflect::Get, CACHE_TTL_METADATA, &[Target::Handler])?;
            if ttl.is_nullish() {
                ttl = context.reflect(Reflect::Get, CACHE_TTL_METADATA, &[Target::Class])?;
            }
            if !key.truthy() {
                return Ok(next.handle());
            }
            let cache = this.cache()?;
            let value = js::await_value(cache.get(key.clone())).await?;
            // `setHeadersWhenHttp(context, value)`
            context.set_response_header("X-Cache", if value.is_nullish() { "MISS" } else { "HIT" });
            if !value.is_nullish() {
                // `of(value)`
                return Ok(rx::Observable::value(move || value.clone()));
            }
            let store = rx::tap(move |response, _| {
                // `tap(async (response) => { await this.cacheManager.set(...args) })`:
                // nobody waits for it.
                let ttl = if ttl.is_nullish() {
                    Value::Undefined
                } else {
                    ttl.clone()
                };
                cache.set(key.clone(), response, ttl);
                Ok(Value::Undefined)
            });
            rx::pipe(&next.handle(), "next.handle().pipe", vec![store])
        }))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cache(ttl: Option<f64>) -> Arc<Cache> {
        di::cast::<Cache>(&Cache::construct(ttl).unwrap())
    }

    #[test]
    fn entries_are_kept_by_reference_and_expire_after_their_ttl() {
        let _realm = crate::realm::enter();
        let forever = cache(None);
        let list = Value::array(vec![]);
        forever.set(Value::str("/"), list.clone(), Value::Undefined);
        js::run_microtasks();
        js::push(&list, "list.push", vec![Value::Number(1.0)]).unwrap();
        let hit = forever.lookup(&Value::str("/")).unwrap();
        assert_eq!(
            js::json::stringify(&hit)
                .unwrap()
                .unwrap()
                .to_string_lossy(),
            "[1]"
        );
        // `1` and `"1"` are one key; `0` means no expiry; a negative TTL has expired.
        forever.set(Value::Number(1.0), Value::str("one"), Value::Number(0.0));
        forever.set(Value::str("gone"), Value::str("x"), Value::Number(-1.0));
        js::run_microtasks();
        assert!(
            forever
                .lookup(&Value::str("1"))
                .unwrap()
                .strict_equals(&Value::str("one"))
        );
        assert!(matches!(
            forever.lookup(&Value::str("gone")).unwrap(),
            Value::Undefined
        ));
        // The module's TTL applies when `set` gets none.
        let short = cache(Some(-1.0));
        short.set(Value::str("k"), Value::str("v"), Value::Undefined);
        short.set(Value::str("kept"), Value::str("v"), Value::Number(60_000.0));
        js::run_microtasks();
        assert!(matches!(
            short.lookup(&Value::str("k")).unwrap(),
            Value::Undefined
        ));
        assert!(
            short
                .lookup(&Value::str("kept"))
                .unwrap()
                .strict_equals(&Value::str("v"))
        );
    }

    #[test]
    fn set_resolves_to_the_value_and_del_and_clear_to_true() {
        let _realm = crate::realm::enter();
        let c = cache(None);
        let Value::Promise(set) = c.set(Value::str("a"), Value::Number(2.0), Value::Undefined)
        else {
            panic!()
        };
        let Value::Promise(get) = c.get(Value::str("a")) else {
            panic!()
        };
        js::run_microtasks();
        assert!(
            set.result()
                .unwrap()
                .unwrap()
                .strict_equals(&Value::Number(2.0))
        );
        // `get` started before the entry was stored: Keyv reads the `Map` at once.
        assert!(matches!(get.result().unwrap().unwrap(), Value::Undefined));
        let Ok(Value::Promise(del)) = c.del(Value::str("a")) else {
            panic!()
        };
        let Value::Promise(clear) = c.clear() else {
            panic!()
        };
        js::run_microtasks();
        assert!(
            del.result()
                .unwrap()
                .unwrap()
                .strict_equals(&Value::Bool(true))
        );
        assert!(
            clear
                .result()
                .unwrap()
                .unwrap()
                .strict_equals(&Value::Bool(true))
        );
    }
}
