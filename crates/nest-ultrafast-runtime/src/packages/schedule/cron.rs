//! cron 4.4.0's `CronTime` (`dist/time.js`, `dist/constants.js`): the parser of a cron
//! expression, with cron's exact error messages, and the search for its next fire instant
//! (`sendAt()` / `getNextDateFrom()`), including luxon 3.7's handling of the wall-clock
//! times a DST change skips or repeats.
//!
//! The search runs as cron's does: the start's wall-clock fields in the job's zone are
//! rebuilt as a "fake UTC" luxon `DateTime` (milliseconds dropped), stepped field by field
//! in UTC calendar arithmetic until every field matches, then read back as a wall-clock
//! time in the zone (luxon's `fixOffset`, whose first guess is the zone's offset NOW), and
//! finally moved by cron's DST fix-ups: back to the end of a spring-forward gap when the
//! zone's offset differs from that of January 1st, else to the earlier of two repeated
//! times (one hour or half an hour back) when that is still after the start.
//!
//! Checked against the real packages under Node by `tests/cron.rs`.

use super::zone::Zone;
use crate::js::{JsString, Value, string_methods::change_case};

const SECOND: usize = 0;
const MINUTE: usize = 1;
const HOUR: usize = 2;
const DAY_OF_MONTH: usize = 3;
const MONTH: usize = 4;
const DAY_OF_WEEK: usize = 5;

/// `TIME_UNITS` with their `CONSTRAINTS` and `PARSE_DEFAULTS`, and the key count that
/// means "every value" (`Object.keys(this[unit]).length !== n` in `getNextDateFrom`).
const UNITS: [(&str, u32, u32, &str, u32); 6] = [
    ("second", 0, 59, "0", 60),
    ("minute", 0, 59, "*", 60),
    ("hour", 0, 23, "*", 24),
    ("dayOfMonth", 1, 31, "*", 31),
    ("month", 1, 12, "*", 12),
    ("dayOfWeek", 0, 7, "*", 7),
];

/// `PRESETS`.
const PRESETS: &[(&str, &str)] = &[
    ("@yearly", "0 0 0 1 1 *"),
    ("@monthly", "0 0 0 1 * *"),
    ("@weekly", "0 0 0 * * 0"),
    ("@daily", "0 0 0 * * *"),
    ("@hourly", "0 0 * * * *"),
    ("@minutely", "0 * * * * *"),
    ("@secondly", "* * * * * *"),
    ("@weekdays", "0 0 0 * * 1-5"),
    ("@weekends", "0 0 0 * * 0,6"),
];

/// `ALIASES`.
const ALIASES: &[(&str, u32)] = &[
    ("jan", 1),
    ("feb", 2),
    ("mar", 3),
    ("apr", 4),
    ("may", 5),
    ("jun", 6),
    ("jul", 7),
    ("aug", 8),
    ("sep", 9),
    ("oct", 10),
    ("nov", 11),
    ("dec", 12),
    ("sun", 0),
    ("mon", 1),
    ("tue", 2),
    ("wed", 3),
    ("thu", 4),
    ("fri", 5),
    ("sat", 6),
];

const MS_PER_SECOND: i64 = 1000;
const MS_PER_MINUTE: i64 = 60 * MS_PER_SECOND;
const MS_PER_HOUR: i64 = 60 * MS_PER_MINUTE;
const MS_PER_DAY: i64 = 24 * MS_PER_HOUR;

/// A parsed cron expression in its zone.
#[derive(Debug, Clone, PartialEq)]
pub struct CronTime {
    source: String,
    zone: Zone,
    /// The keys of `this.second` ... `this.dayOfWeek`, as bit sets.
    fields: [u64; 6],
}

/// A luxon `DateTime`: an instant and the offset (minutes) luxon carries with it.
#[derive(Debug, Clone, Copy)]
struct DateTime {
    ts: f64,
    o: f64,
}

/// Calendar fields of a time value in UTC.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Fields {
    year: i64,
    month: i64,
    day: i64,
    hour: i64,
    minute: i64,
    second: i64,
    millisecond: i64,
}

/// Days from 1970-01-01 to a proleptic Gregorian date (month 1-12; day may overflow).
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let m = month;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468 + (day - 1)
}

/// The date of a day number (days from 1970-01-01).
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

/// `new Date(ms)`'s UTC fields (ms already integral).
fn fields_of(ms: i64) -> Fields {
    let days = ms.div_euclid(MS_PER_DAY);
    let rest = ms.rem_euclid(MS_PER_DAY);
    let (year, month, day) = civil_from_days(days);
    Fields {
        year,
        month,
        day,
        hour: rest / MS_PER_HOUR,
        minute: rest % MS_PER_HOUR / MS_PER_MINUTE,
        second: rest % MS_PER_MINUTE / MS_PER_SECOND,
        millisecond: rest % MS_PER_SECOND,
    }
}

/// `Date.UTC(...)` of in-range fields.
fn ms_of(f: Fields) -> i64 {
    days_from_civil(f.year, f.month, f.day) * MS_PER_DAY
        + f.hour * MS_PER_HOUR
        + f.minute * MS_PER_MINUTE
        + f.second * MS_PER_SECOND
        + f.millisecond
}

fn is_leap(year: i64) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}

/// luxon's `daysInMonth` (month 1-12).
fn days_in_month(year: i64, month: i64) -> i64 {
    match month {
        2 if is_leap(year) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

impl DateTime {
    /// luxon's `tsToObj(ts, o)`: the wall-clock fields (and their UTC time value).
    fn local(self) -> Option<i64> {
        let local = (self.ts + self.o * 60.0 * 1000.0).trunc();
        local.is_finite().then_some(local as i64)
    }

    fn fields(self) -> Option<Fields> {
        self.local().map(fields_of)
    }

    fn hour(self) -> Option<i64> {
        self.fields().map(|f| f.hour)
    }

    fn minute(self) -> Option<i64> {
        self.fields().map(|f| f.minute)
    }

    /// `dt.minus({ hour/minute: n })` (luxon's `adjustTime` with only clock units): the
    /// instant re-resolved from its own fields and offset, minus `ms`, with the zone's
    /// offset at the new instant.
    fn minus(self, zone: &Zone, ms: f64) -> DateTime {
        let local = self.local().map_or(f64::NAN, |l| l as f64);
        let (ts, _) = zone.resolve(local, self.o);
        let ts = ts - ms;
        DateTime {
            ts,
            o: zone.offset_at(ts),
        }
    }
}

/// JavaScript's `\s` (WhiteSpace and LineTerminator), as `trim()` and `split(/\s+/)` use it.
fn is_js_space(c: char) -> bool {
    matches!(
        c,
        '\u{9}' | '\u{a}' | '\u{b}' | '\u{c}' | '\u{d}' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200a}'
                | '\u{2028}'
                | '\u{2029}'
                | '\u{202f}'
                | '\u{205f}'
                | '\u{3000}'
                | '\u{feff}'
    )
}

/// `RE_RANGE = /^(\d+)(?:-(\d+))?(?:\/(\d+))?$/`: lower, upper and step digits.
fn match_range(s: &str) -> Option<(&str, Option<&str>, Option<&str>)> {
    let digits = |from: usize| {
        from + s.as_bytes()[from..]
            .iter()
            .take_while(|b| b.is_ascii_digit())
            .count()
    };
    let bytes = s.as_bytes();
    let end = digits(0);
    if end == 0 {
        return None;
    }
    let lower = &s[..end];
    let mut at = end;
    let mut upper = None;
    if bytes.get(at) == Some(&b'-') {
        let stop = digits(at + 1);
        if stop == at + 1 {
            return None;
        }
        upper = Some(&s[at + 1..stop]);
        at = stop;
    }
    let mut step = None;
    if bytes.get(at) == Some(&b'/') {
        let stop = digits(at + 1);
        if stop == at + 1 {
            return None;
        }
        step = Some(&s[at + 1..stop]);
        at = stop;
    }
    (at == s.len()).then_some((lower, upper, step))
}

/// `parseInt(digits, 10)` of ASCII digits.
fn parse_int(digits: &str) -> f64 {
    digits.parse().unwrap_or(f64::NAN)
}

/// cron's `_parseField(value, unit)`: the field's bit set, or cron's error message.
fn parse_field(value: &str, unit: usize) -> Result<u64, String> {
    let (name, low, high, _, _) = UNITS[unit];
    for field in value.split(',') {
        if let Some(index) = field.find('*')
            && index != 0
        {
            return Err(format!(
                "Field ({field}) has an invalid wildcard expression"
            ));
        }
    }
    let value = value.replace('*', &format!("{low}-{high}"));
    let (low, high) = (f64::from(low), f64::from(high));
    let mut set = 0u64;
    for range in value.split(',') {
        let Some((lower, upper, step)) = match_range(range) else {
            return Err(format!("Field ({name}) cannot be parsed"));
        };
        let lower = parse_int(lower);
        let upper = upper.map(parse_int);
        let step = parse_int(step.unwrap_or("1"));
        if step == 0.0 {
            return Err(format!("Field ({name}) has a step of zero"));
        }
        if let Some(upper) = upper
            && lower > upper
        {
            return Err(format!("Field ({name}) has an invalid range"));
        }
        let out_of_range =
            lower < low || upper.is_some_and(|u| u > high) || (upper.is_none() && lower > high);
        if out_of_range {
            return Err(format!("Field value ({value}) is out of range"));
        }
        // In range from here on, so `~~Math.abs(x)` and the clamps keep the values.
        let upper = upper.unwrap_or(if step_defined(range) { high } else { lower });
        let mut pointer = lower;
        loop {
            set |= 1 << (pointer as u32);
            pointer += step;
            if pointer > upper {
                break;
            }
        }
        if unit == DAY_OF_WEEK {
            if set & 1 == 0 && set & (1 << 7) != 0 {
                set |= 1;
            }
            set &= !(1 << 7);
        }
    }
    Ok(set)
}

fn step_defined(range: &str) -> bool {
    range.contains('/')
}

/// `source.replace(/[a-z]{1,3}/gi, alias => ALIASES[alias] ?? throw)`.
fn replace_aliases(source: &str) -> Result<String, String> {
    let mut out = String::with_capacity(source.len());
    let mut chars = source.char_indices().peekable();
    while let Some((start, c)) = chars.next() {
        if !c.is_ascii_alphabetic() {
            out.push(c);
            continue;
        }
        let mut end = start + 1;
        for _ in 0..2 {
            match chars.peek() {
                Some(&(i, next)) if next.is_ascii_alphabetic() => {
                    end = i + 1;
                    chars.next();
                }
                _ => break,
            }
        }
        let alias = &source[start..end];
        match ALIASES.iter().find(|(name, _)| *name == alias) {
            Some((_, n)) => out.push_str(&n.to_string()),
            None => return Err(format!("Unknown alias: {alias}")),
        }
    }
    Ok(out)
}

impl CronTime {
    /// `new CronTime(source, ...)` of a cron expression in `zone`: the parsed expression,
    /// or the message of the `CronError` cron 4.4.0 throws, exactly.
    pub fn parse(source: &str, zone: Zone) -> Result<CronTime, String> {
        let lowered = match change_case(&JsString::from(source), false) {
            Value::String(s) => s.to_string_lossy(),
            _ => source.to_lowercase(),
        };
        let preset = PRESETS
            .iter()
            .find(|(name, _)| *name == lowered)
            .map_or(lowered.as_str(), |(_, expansion)| expansion);
        let replaced = replace_aliases(preset)?;
        let trimmed = replaced.trim_matches(is_js_space);
        let units: Vec<&str> = if trimmed.is_empty() {
            vec![""]
        } else {
            trimmed
                .split(is_js_space)
                .filter(|u| !u.is_empty())
                .collect()
        };
        if units.len() < UNITS.len() - 1 {
            return Err("Too few fields".to_owned());
        }
        if units.len() > UNITS.len() {
            return Err("Too many fields".to_owned());
        }
        let skipped = UNITS.len() - units.len();
        let mut fields = [0u64; 6];
        for (unit, field) in fields.iter_mut().enumerate() {
            let value = unit
                .checked_sub(skipped)
                .map_or(UNITS[unit].3, |i| units[i]);
            *field = parse_field(value, unit)?;
        }
        Ok(CronTime {
            source: source.to_owned(),
            zone,
            fields,
        })
    }

    /// The expression as written (`cronTime.source`).
    pub fn source(&self) -> &str {
        &self.source
    }

    /// The zone the expression runs in.
    pub fn zone(&self) -> &Zone {
        &self.zone
    }

    /// The parsed fields as bit sets of their values, in `TIME_UNITS` order (second,
    /// minute, hour, day of month, month, day of week with 7 folded into 0).
    #[doc(hidden)]
    pub fn field_sets(&self) -> [u64; 6] {
        self.fields
    }

    /// The next fire instant after `instant_ms` (epoch milliseconds), as cron's
    /// `sendAt()`/`getNextDateFrom()` finds it: epoch milliseconds, or NaN where cron
    /// throws (no date within 8 years, whose message carries the current date; a start
    /// outside the years 1000-9999) or where that bound cannot be reproduced (see
    /// [`CronTime::next_from`]).
    pub fn next_after(&self, instant_ms: f64) -> f64 {
        self.next_from(instant_ms, instant_ms)
    }

    /// `getNextDateFrom(start)` with luxon's clock reading `now_ms` (`Settings.now()`),
    /// as `sendAt(n)` chains it: the start in the zone, the next fire instant after it.
    ///
    /// cron gives up past `DateTime.now().plus({ years: 8 })` in the PROCESS zone. A date
    /// that close to the bound (Feb 29 jobs around 2100) reads the process zone
    /// ([`Zone::system`]) at that moment, as luxon does; when it is not reproduced, NaN.
    pub fn next_from(&self, start_ms: f64, now_ms: f64) -> f64 {
        let zone = &self.zone;
        let start = DateTime {
            ts: start_ms,
            o: zone.offset_at(start_ms),
        };
        // `DateTime.fromFormat('yyyy-M-d H:m:s', { zone: 'UTC' })` of the start's fields:
        // `yyyy` takes exactly four digits.
        let Some(f) = start.fields() else {
            return f64::NAN;
        };
        if !(1000..=9999).contains(&f.year) {
            return f64::NAN;
        }
        let mut date = ms_of(Fields {
            millisecond: 0,
            ..f
        });
        let first = date;
        // Below this, every process zone's bound is further away (its offsets now and then
        // differ by about a day at most, and `plus({ years: 8 })` clamps Feb 29 by one more).
        let Some(utc_bound) = max_match(&Zone::utc(), now_ms) else {
            return f64::NAN;
        };
        let surely_before = utc_bound - 3.0 * MS_PER_DAY as f64;
        let mut exact_bound = None;
        let has = |unit: usize, value: i64| self.fields[unit] & (1 << value) != 0;
        let all = |unit: usize| self.fields[unit].count_ones() == UNITS[unit].4;
        loop {
            if date as f64 > surely_before {
                let bound = *exact_bound.get_or_insert_with(|| {
                    Zone::system()
                        .ok()
                        .and_then(|system| max_match(&system, now_ms))
                        .unwrap_or(f64::NAN)
                });
                // NaN: the process zone is not reproduced.
                if bound.is_nan() || date as f64 > bound {
                    return f64::NAN;
                }
            }
            let d = fields_of(date);
            if !has(MONTH, d.month) && !all(MONTH) {
                let (year, month) = if d.month == 12 {
                    (d.year + 1, 1)
                } else {
                    (d.year, d.month + 1)
                };
                date = days_from_civil(year, month, 1) * MS_PER_DAY;
                continue;
            }
            let weekday = (date.div_euclid(MS_PER_DAY) + 4).rem_euclid(7);
            let dom = has(DAY_OF_MONTH, d.day);
            let dow = has(DAY_OF_WEEK, weekday);
            let (dom_all, dow_all) = (all(DAY_OF_MONTH), all(DAY_OF_WEEK));
            if (!dom && !dom_all && !(dow && !dow_all)) || (!dow && !dow_all && !(dom && !dom_all))
            {
                date = (date.div_euclid(MS_PER_DAY) + 1) * MS_PER_DAY;
                continue;
            }
            if !has(HOUR, d.hour) && !all(HOUR) {
                date = (date.div_euclid(MS_PER_HOUR) + 1) * MS_PER_HOUR;
                continue;
            }
            if !has(MINUTE, d.minute) && !all(MINUTE) {
                date = (date.div_euclid(MS_PER_MINUTE) + 1) * MS_PER_MINUTE;
                continue;
            }
            if date == first || (!has(SECOND, d.second) && !all(SECOND)) {
                date += MS_PER_SECOND;
                continue;
            }
            break;
        }
        let found = fields_of(date);
        let guess = zone.offset_at(now_ms);
        // `DateTime.fromFormat(..., { zone: timeZone })`.
        let (ts, o) = zone.resolve(date as f64, guess);
        let mut date = DateTime { ts, o };
        let Some(year) = date.fields().map(|f| f.year) else {
            return f64::NAN;
        };
        let reference = days_from_civil(year, 1, 1) * MS_PER_DAY;
        let (_, reference_offset) = zone.resolve(reference as f64, guess);
        if (Some(found.hour) != date.hour() || Some(found.minute) != date.minute())
            && reference_offset != date.o
        {
            // Spring forward: walk back to the first minute after the gap.
            while date.minus(zone, 60.0 * 1000.0).o != reference_offset {
                date = date.minus(zone, 60.0 * 1000.0);
            }
            return date.ts;
        }
        // Fall back: the earlier of two repeated times, if still after the start.
        let hour_test = date.minus(zone, 3600.0 * 1000.0);
        let two_hour_test = date.minus(zone, 2.0 * 3600.0 * 1000.0);
        if (hour_test.hour() == date.hour() || two_hour_test.hour() == hour_test.hour())
            && hour_test.ts > start.ts
        {
            date = hour_test;
        }
        let half_hour_test = date.minus(zone, 30.0 * 60.0 * 1000.0);
        if (half_hour_test.minute() == date.minute()
            || hour_test.minute() == half_hour_test.minute())
            && half_hour_test.ts > start.ts
        {
            date = half_hour_test;
        }
        date.ts
    }
}

/// `DateTime.now().plus({ years: 8 })` in `zone` (luxon's `adjustTime`: the wall-clock
/// fields with the year moved and Feb 29 clamped, resolved from the offset now).
fn max_match(zone: &Zone, now_ms: f64) -> Option<f64> {
    let now = DateTime {
        ts: now_ms,
        o: zone.offset_at(now_ms),
    };
    let mut f = now.fields()?;
    f.year += 8;
    f.day = f.day.min(days_in_month(f.year, f.month));
    let (ts, _) = zone.resolve(ms_of(f) as f64, now.o);
    Some(ts)
}
