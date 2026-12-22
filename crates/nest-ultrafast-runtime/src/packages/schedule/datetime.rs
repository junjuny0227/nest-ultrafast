//! The part of luxon 3.7's `DateTime` that cron 4.4 hands to applications
//! (`job.nextDate()`, `nextDates(n)`, `cronTime.sendAt()`, `getNextDateFrom()`): an
//! instant, the offset luxon carries with it, and its zone ([`Zone`], which knows whether
//! it is a fixed offset). Only what such a value is used for is reproduced: `toISO()`
//! (`toJSON()` and `toString()` are the same text), `toMillis()`/`valueOf()` and
//! `toJSDate()`. Everything else of luxon's API is the frontend's refusal.
//!
//! `toISO()` follows luxon's `toISODate`/`toISOTime` (`src/datetime.js`): the wall-clock
//! fields at the instant in the zone (`tsToObj`: the time value moved by the offset, read
//! as UTC), the year in four digits (six with a sign outside 0-9999), milliseconds always,
//! then `Z` for a fixed zero offset and `±hh:mm` otherwise (`Etc/UTC` and the process zone
//! write `+00:00`; offsets of local mean time keep their whole minutes, `+08:27`).

use std::sync::Arc;

use super::{cron::civil_from_days, zone::Zone};
use crate::{
    Outcome, Thrown,
    js::{
        Object, Value,
        node::{LuxonDateTime, NodeObject},
    },
};

/// luxon's `DateTime.toString()` of an invalid `DateTime` (`INVALID`).
pub const INVALID: &str = "Invalid DateTime";

/// A luxon `DateTime`.
#[derive(Debug, Clone, PartialEq)]
pub struct DateTime {
    /// Epoch milliseconds (`this.ts`); NaN for an invalid `DateTime`.
    ts: f64,
    /// The offset in minutes east of UTC luxon keeps with the instant (`this.o`).
    o: f64,
    zone: Zone,
}

const MS_PER_DAY: i64 = 86_400_000;

/// `padStart(n, width)` of luxon's `util.js`: the sign, then the digits zero-padded.
fn pad(n: i64, width: usize) -> String {
    if n < 0 {
        format!("-{:0width$}", n.unsigned_abs())
    } else {
        format!("{n:0width$}")
    }
}

impl DateTime {
    /// A `DateTime` as luxon's arithmetic leaves it: the instant, the offset it computed
    /// for it, and the zone.
    pub(super) fn new(ts: f64, o: f64, zone: Zone) -> DateTime {
        DateTime { ts, o, zone }
    }

    /// `DateTime.fromMillis(ms, { zone })` and `dt.setZone(zone)`: the zone's offset at
    /// the instant. NaN makes an invalid `DateTime`.
    pub fn from_millis(ms: f64, zone: Zone) -> DateTime {
        let o = zone.offset_at(ms);
        DateTime { ts: ms, o, zone }
    }

    /// `DateTime.fromJSDate(date)` of a `Date`'s time value: the process zone (luxon's
    /// default zone), or the refusal of a process zone this runtime does not reproduce.
    pub fn from_js_date(ms: f64) -> Result<DateTime, String> {
        Ok(DateTime::from_millis(ms, Zone::system()?))
    }

    /// `DateTime.local()` / `DateTime.now()` with the clock at `now_ms`.
    pub fn local(now_ms: f64) -> Result<DateTime, String> {
        DateTime::from_js_date(now_ms)
    }

    /// `dt.setZone(zone)`.
    pub fn set_zone(&self, zone: Zone) -> DateTime {
        DateTime::from_millis(self.ts, zone)
    }

    /// `dt.isValid`: a time value whose wall-clock fields `Date` can hold (luxon's
    /// constructor reads them with `new Date(ts + o * 60000)`).
    pub fn is_valid(&self) -> bool {
        self.wall_clock().is_some()
    }

    /// `tsToObj(ts, o)`'s time value: the wall-clock fields read as UTC, truncated to
    /// whole milliseconds as `TimeClip` does; `None` where `Date` gives NaN.
    fn wall_clock(&self) -> Option<i64> {
        let local = (self.ts + self.o * 60.0 * 1000.0).trunc();
        (local.abs() <= 8.64e15).then_some(local as i64)
    }

    /// `dt.toMillis()` (and `valueOf()`): the epoch milliseconds, NaN when invalid.
    pub fn to_millis(&self) -> f64 {
        if self.is_valid() { self.ts } else { f64::NAN }
    }

    /// `dt.valueOf()`.
    pub fn value_of(&self) -> f64 {
        self.to_millis()
    }

    /// `dt.offset`: minutes east of UTC, NaN when invalid.
    pub fn offset(&self) -> f64 {
        if self.is_valid() { self.o } else { f64::NAN }
    }

    /// The zone (`dt.zone`).
    pub fn zone(&self) -> &Zone {
        &self.zone
    }

    /// `dt.toJSDate()`: `new Date(ts)`.
    pub fn to_js_date(&self) -> Value {
        Value::date(self.to_millis())
    }

    /// `dt.toISO()`: `None` (luxon's `null`) when invalid.
    pub fn to_iso(&self) -> Option<String> {
        let local = self.wall_clock()?;
        let (year, month, day) = civil_from_days(local.div_euclid(MS_PER_DAY));
        let rest = local.rem_euclid(MS_PER_DAY);
        let mut text = String::with_capacity(29);
        // `toISODate`.
        let long = !(0..=9999).contains(&year);
        if long && year >= 0 {
            text.push('+');
        }
        text.push_str(&pad(year, if long { 6 } else { 4 }));
        text.push_str(&format!(
            "-{month:02}-{day:02}T{:02}:{:02}:{:02}.{:03}",
            rest / 3_600_000,
            rest % 3_600_000 / 60_000,
            rest % 60_000 / 1000,
            rest % 1000
        ));
        // `toISOTime`'s offset.
        let o = self.o;
        if self.zone.is_universal() && o == 0.0 {
            text.push('Z');
        } else {
            let (sign, magnitude) = if o < 0.0 { ('-', -o) } else { ('+', o) };
            text.push(sign);
            text.push_str(&pad((magnitude / 60.0).trunc() as i64, 2));
            text.push(':');
            text.push_str(&pad((magnitude % 60.0).trunc() as i64, 2));
        }
        Some(text)
    }

    /// `dt.toJSON()`: the ISO text (`null` when invalid).
    pub fn to_json(&self) -> Option<String> {
        self.to_iso()
    }
}

/// `dt.toString()`: the ISO text, or [`INVALID`].
impl std::fmt::Display for DateTime {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.to_iso() {
            Some(iso) => f.write_str(&iso),
            None => f.write_str(INVALID),
        }
    }
}

impl DateTime {
    /// The `DateTime` as the JavaScript value translated code holds
    /// ([`NodeObject::DateTime`]).
    pub fn value(self) -> Value {
        Value::from_object(Object::node_object(NodeObject::DateTime(Box::new(
            LuxonDateTime {
                iso: self.to_iso(),
                millis: self.to_millis(),
                state: Arc::new(self),
            },
        ))))
    }

    /// The `DateTime` `value` is, if it is one.
    pub fn of(value: &Value) -> Option<DateTime> {
        let Value::Object(object) = value else {
            return None;
        };
        match object.borrow().node() {
            Some(NodeObject::DateTime(dt)) => Arc::clone(&dt.state)
                .downcast::<DateTime>()
                .ok()
                .map(|dt| (*dt).clone()),
            _ => None,
        }
    }
}

/// `dt.method()` of a `DateTime` (the package call `luxon.dateTime(dt, method)`): the
/// subset nest-ultrafast reproduces, which the frontend checks too.
pub fn call(dt: &Value, method: &str) -> Outcome {
    let Some(date) = DateTime::of(dt) else {
        return Err(Thrown::unsupported(format!(
            "`{method}()` of a value that is no luxon `DateTime` of cron"
        )));
    };
    Ok(match method {
        "toISO" | "toJSON" => date.to_iso().map_or(Value::Null, |iso| Value::str(&iso)),
        "toString" => Value::str(&date.to_string()),
        "toMillis" | "valueOf" => Value::Number(date.to_millis()),
        "toJSDate" => date.to_js_date(),
        other => {
            return Err(Thrown::unsupported(format!(
                "`{other}()` of a luxon `DateTime`"
            )));
        }
    })
}
