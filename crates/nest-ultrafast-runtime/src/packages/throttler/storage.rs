//! `ThrottlerStorageService` of `@nestjs/throttler` (throttler.service.js), the in-memory
//! storage `ThrottlerModule` provides as `ThrottlerStorage` unless its options name
//! another (which the build refuses).
//!
//! Per key a record of hits per throttler name, the window's end (`expiresAt`), and a
//! block (`isBlocked`, `blockExpiresAt`); each hit expires `ttl` milliseconds after it
//! (6.7.1 and later keep the expiry times and prune them on the next hit; 6.6.0 and 6.7.0
//! decrement the count from a timer at that time, which counts the same). Releases before
//! 6.8.0 lift an expired block after recording the hit, 6.8.0 and later before it
//! (`MODELLED_IN.throttlerBlockOrder`): that differs only for `limit: 0`, which needs
//! 6.7.1 or later anyway. The unref'd 60 s sweep of idle records only frees memory and is
//! left out.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, PoisonError},
};

use crate::{
    Outcome, Thrown,
    di::{self, Instance},
    js::{self, JsString, Value, date},
};

/// One key's record (`this.storage.get(key)` and `this.hitExpirations.get(key)`).
struct Record {
    /// `totalHits`: a `Map` from throttler name to the count, in insertion order.
    total_hits: Vec<(JsString, f64)>,
    expires_at: f64,
    block_expires_at: f64,
    is_blocked: bool,
    /// Hit expiry times per throttler name.
    hit_expirations: Vec<(JsString, Vec<f64>)>,
}

impl Record {
    fn hits(&self, name: &JsString) -> f64 {
        self.total_hits
            .iter()
            .find(|(n, _)| n == name)
            .map_or(f64::NAN, |(_, hits)| *hits)
    }

    fn set_hits(&mut self, name: &JsString, hits: f64) {
        match self.total_hits.iter_mut().find(|(n, _)| n == name) {
            Some((_, slot)) => *slot = hits,
            None => self.total_hits.push((name.clone(), hits)),
        }
    }

    /// `getHitExpirations(key, name)`, created empty when missing.
    fn expirations(&mut self, name: &JsString) -> &mut Vec<f64> {
        let index = match self.hit_expirations.iter().position(|(n, _)| n == name) {
            Some(index) => index,
            None => {
                self.hit_expirations.push((name.clone(), Vec::new()));
                self.hit_expirations.len() - 1
            }
        };
        &mut self.hit_expirations[index].1
    }

    /// `pruneExpiredHits(key, name)`
    fn prune(&mut self, name: &JsString) {
        let now = date::now();
        let expirations = self.expirations(name);
        expirations.retain(|&expires_at| expires_at > now);
        let count = expirations.len() as f64;
        self.set_hits(name, count);
    }

    /// `fireHitCount(key, name, ttl)`
    fn fire(&mut self, name: &JsString, ttl: f64) {
        let hits = self.hits(name);
        self.set_hits(name, hits + 1.0);
        self.expirations(name).push(date::now() + ttl);
    }

    /// `resetBlockedRequest(key, name)`
    fn reset_block(&mut self, name: &JsString) {
        self.is_blocked = false;
        self.set_hits(name, 0.0);
        self.expirations(name).clear();
    }

    /// `getExpirationTime(key)`
    fn time_to_expire(&self) -> f64 {
        ((self.expires_at - date::now()) / 1000.0).ceil()
    }

    /// `getBlockExpirationTime(key)`
    fn time_to_block_expire(&self) -> f64 {
        ((self.block_expires_at - date::now()) / 1000.0).ceil()
    }
}

/// What `increment()` resolves with.
struct Hit {
    total_hits: f64,
    time_to_expire: f64,
    is_blocked: bool,
    time_to_block_expire: f64,
}

impl Hit {
    /// `{ totalHits, timeToExpire, isBlocked, timeToBlockExpire }`
    fn value(&self) -> Value {
        Value::object(vec![
            ("totalHits", Value::Number(self.total_hits)),
            ("timeToExpire", Value::Number(self.time_to_expire)),
            ("isBlocked", Value::Bool(self.is_blocked)),
            (
                "timeToBlockExpire",
                Value::Number(self.time_to_block_expire),
            ),
        ])
    }
}

/// The storage of one `ThrottlerModule`.
pub struct Storage {
    records: Mutex<HashMap<Vec<u16>, Record>>,
    /// 6.8.0 and later: an expired block is lifted before the hit is recorded.
    reset_before_hit: bool,
}

impl Storage {
    /// `new ThrottlerStorageService()`
    pub fn construct(reset_before_hit: bool) -> Result<Instance, Thrown> {
        Ok(Arc::new(Storage {
            records: Mutex::new(HashMap::new()),
            reset_before_hit,
        }))
    }

    /// The storage's methods by name, for `this.storageService.increment(...)` in the
    /// guard's code.
    pub fn dispatch(instance: &Instance, method: &str, args: Vec<Value>) -> Option<Outcome> {
        let this = di::cast::<Storage>(instance);
        let arg = |i| di::arg(&args, i);
        Some(match method {
            "increment" => this
                .increment(&arg(0), &arg(1), &arg(2), &arg(3), &arg(4))
                .map(|hit| {
                    let value = hit.value();
                    // `async increment(...)`
                    js::async_fn(async move { Ok(value) })
                }),
            _ => return None,
        })
    }

    /// `increment(key, ttl, limit, blockDuration, throttlerName)`: the guard passes
    /// numbers (`toNumber`) and the throttler's name; a key of the application's
    /// `generateKey()` that is not a string (a `Map` key by identity) is refused.
    fn increment(
        &self,
        key: &Value,
        ttl: &Value,
        limit: &Value,
        block_duration: &Value,
        name: &Value,
    ) -> Result<Hit, Thrown> {
        let Value::String(key) = key else {
            return Err(Thrown::unsupported(
                "a throttler key that is not a string (`generateKey()` must return a string here)"
                    .to_owned(),
            ));
        };
        let Value::String(name) = name else {
            return Err(Thrown::unsupported(
                "a throttler name that is not a string".to_owned(),
            ));
        };
        let number = |value: &Value| match value {
            Value::Number(n) => Ok(*n),
            _ => Err(Thrown::unsupported(
                "a throttler limit, ttl or block duration that is not a number".to_owned(),
            )),
        };
        let (ttl, limit, block_duration) = (number(ttl)?, number(limit)?, number(block_duration)?);
        let mut records = self.records.lock().unwrap_or_else(PoisonError::into_inner);
        let record = records
            .entry(key.units().to_vec())
            .or_insert_with(|| Record {
                total_hits: vec![(name.clone(), 0.0)],
                expires_at: date::now() + ttl,
                block_expires_at: 0.0,
                is_blocked: false,
                hit_expirations: Vec::new(),
            });
        record.prune(name);
        let mut time_to_expire = record.time_to_expire();
        if time_to_expire <= 0.0 {
            record.expires_at = date::now() + ttl;
            time_to_expire = record.time_to_expire();
        }
        if block_duration <= 0.0 {
            return Ok(increment_without_block(
                record,
                ttl,
                limit,
                name,
                time_to_expire,
            ));
        }
        if self.reset_before_hit && record.is_blocked && record.time_to_block_expire() <= 0.0 {
            record.reset_block(name);
        }
        if !record.is_blocked {
            record.fire(name, ttl);
        }
        if record.hits(name) > limit && !record.is_blocked {
            record.is_blocked = true;
            record.block_expires_at = date::now() + block_duration;
        }
        let time_to_block_expire = record.time_to_block_expire();
        if !self.reset_before_hit && time_to_block_expire <= 0.0 && record.is_blocked {
            record.reset_block(name);
            record.fire(name, ttl);
        }
        Ok(Hit {
            total_hits: record.hits(name),
            time_to_expire,
            is_blocked: record.is_blocked,
            time_to_block_expire,
        })
    }
}

/// `incrementWithoutBlock(key, ttl, limit, name, timeToExpire)` (`blockDuration <= 0`,
/// 6.7.1 and later).
fn increment_without_block(
    record: &mut Record,
    ttl: f64,
    limit: f64,
    name: &JsString,
    time_to_expire: f64,
) -> Hit {
    let is_blocked = record.hits(name) >= limit;
    if !is_blocked {
        record.fire(name, ttl);
    }
    let hits = record.expirations(name);
    let time_to_block_expire = if hits.is_empty() {
        time_to_expire
    } else {
        let oldest = hits.iter().copied().fold(f64::INFINITY, f64::min);
        ((oldest - date::now()) / 1000.0).ceil()
    };
    Hit {
        total_hits: record.hits(name) + if is_blocked { 1.0 } else { 0.0 },
        time_to_expire,
        is_blocked,
        time_to_block_expire: if is_blocked {
            time_to_block_expire
        } else {
            0.0
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn storage(reset_before_hit: bool) -> Storage {
        Storage {
            records: Mutex::new(HashMap::new()),
            reset_before_hit,
        }
    }

    fn hit(storage: &Storage, limit: f64, block: f64) -> Hit {
        storage
            .increment(
                &Value::str("k"),
                &Value::Number(60_000.0),
                &Value::Number(limit),
                &Value::Number(block),
                &Value::str("default"),
            )
            .unwrap()
    }

    #[test]
    fn counts_hits_then_blocks_for_the_block_duration() {
        let storage = storage(true);
        for n in 1..=3 {
            let h = hit(&storage, 3.0, 5_000.0);
            assert_eq!(
                (h.total_hits, h.is_blocked, h.time_to_expire),
                (f64::from(n), false, 60.0)
            );
        }
        let h = hit(&storage, 3.0, 5_000.0);
        assert_eq!(
            (h.total_hits, h.is_blocked, h.time_to_block_expire),
            (4.0, true, 5.0)
        );
        // Blocked: no further hit is recorded.
        let h = hit(&storage, 3.0, 5_000.0);
        assert_eq!((h.total_hits, h.is_blocked), (4.0, true));
    }

    #[test]
    fn an_expired_block_is_lifted_in_the_release_order() {
        for reset_before_hit in [true, false] {
            let storage = storage(reset_before_hit);
            for _ in 0..2 {
                hit(&storage, 1.0, 5_000.0);
            }
            {
                let mut records = storage.records.lock().unwrap();
                let record = records.values_mut().next().unwrap();
                assert!(record.is_blocked);
                record.block_expires_at = date::now() - 1.0;
            }
            let h = hit(&storage, 1.0, 5_000.0);
            assert_eq!(
                (h.total_hits, h.is_blocked),
                (1.0, false),
                "{reset_before_hit}"
            );
            // `limit: 0` is where the orders differ: 6.8.0 blocks again at once.
            let storage_zero = self::storage(reset_before_hit);
            hit(&storage_zero, 0.0, 5_000.0);
            {
                let mut records = storage_zero.records.lock().unwrap();
                records.values_mut().next().unwrap().block_expires_at = date::now() - 1.0;
            }
            assert_eq!(
                hit(&storage_zero, 0.0, 5_000.0).is_blocked,
                reset_before_hit
            );
        }
    }

    #[test]
    fn without_a_block_duration_requests_over_the_limit_are_refused_only() {
        let storage = storage(true);
        assert!(!hit(&storage, 1.0, 0.0).is_blocked);
        let h = hit(&storage, 1.0, 0.0);
        assert_eq!(
            (h.total_hits, h.is_blocked, h.time_to_block_expire),
            (2.0, true, 60.0)
        );
    }
}
