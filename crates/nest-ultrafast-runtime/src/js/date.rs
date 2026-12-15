//! `Date` (M12): the time values, getters, setters, formats and parser of V8's `Date`,
//! for translated code (`new Date(...)`, `Date.UTC`, `Date.parse`, the prototype methods
//! through `js::builtins`) and for Express and its packages on the wire (`toUTCString()`
//! of `Last-Modified`, `Date.parse()` of `If-Modified-Since`).
//!
//! UTC is exact everywhere: the arithmetic is V8's (`MakeDay`, `MakeTime`, `MakeDate`,
//! `TimeClip` of builtins-date.cc / date.cc, ported with their integer rules). Local time
//! needs the process's time zone, which Node takes from ICU (`TZ`, else
//! `/etc/localtime`) with ICU's own tz data; this runtime has no tz data, so local time
//! is reproduced only when that zone is UTC ([`local_zone`]) and refused (500 + log)
//! otherwise, never computed with a wrong offset.
//!
//! `Date.parse` is V8's ES5 ISO parser (`ParseES5DateTime`) exactly; a string it hands
//! to V8's legacy parser is read only in the IMF-fixdate form HTTP uses, and refused
//! ([`DateParse::Unsupported`]) otherwise, so the caller answers a 500 instead of
//! guessing.

use super::Value;
use crate::exception::Thrown;

/// What `Date.parse(text)` gives.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DateParse {
    /// Milliseconds since the epoch.
    Time(f64),
    /// `NaN`: text without a single digit, which V8 cannot read as a date.
    Invalid,
    /// A form this module does not read, which V8 might.
    Unsupported,
}

const DAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];
const MS_PER_DAY: i64 = 86_400_000;

/// `new Date(ms).toUTCString()`: `Sat, 12 Dec 2026 01:35:44 GMT`.
pub fn utc_string(ms: f64) -> String {
    if !ms.is_finite() || ms.abs() > 8.64e15 {
        return "Invalid Date".to_owned();
    }
    let ms = ms.trunc() as i64;
    let days = ms.div_euclid(MS_PER_DAY);
    let in_day = ms.rem_euclid(MS_PER_DAY);
    let (year, month, day) = civil_from_days(days);
    let weekday = DAYS[(days + 4).rem_euclid(7) as usize];
    let year = if year >= 0 {
        format!("{year:04}")
    } else {
        format!("-{:04}", -year)
    };
    format!(
        "{weekday}, {day:02} {} {year} {:02}:{:02}:{:02} GMT",
        MONTHS[month as usize - 1],
        in_day / 3_600_000,
        in_day / 60_000 % 60,
        in_day / 1000 % 60
    )
}

/// `util.inspect(new Date(ms))`: `toISOString()` (`2026-12-12T01:35:44.000Z`, a year
/// outside 0..=9999 with a sign and six digits), `Invalid Date` for a time `TimeClip`
/// makes `NaN`.
pub fn inspect(ms: f64) -> String {
    if !ms.is_finite() || ms.abs() > 8.64e15 {
        return "Invalid Date".to_owned();
    }
    let ms = ms.trunc() as i64;
    let days = ms.div_euclid(MS_PER_DAY);
    let in_day = ms.rem_euclid(MS_PER_DAY);
    let (year, month, day) = civil_from_days(days);
    let year = if (0..=9999).contains(&year) {
        format!("{year:04}")
    } else if year < 0 {
        format!("-{:06}", -year)
    } else {
        format!("+{year:06}")
    };
    format!(
        "{year}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{:03}Z",
        in_day / 3_600_000,
        in_day / 60_000 % 60,
        in_day / 1000 % 60,
        in_day % 1000
    )
}

/// `Date.parse(text)`; see the module documentation.
pub fn parse(text: &str) -> DateParse {
    match parse_es5(text) {
        Es5::Time(time) => return DateParse::Time(time),
        Es5::Invalid => return DateParse::Invalid,
        Es5::Local(date) => {
            // `ParseDateTimeString`: out of range before the zone matters is NaN.
            if !(-MAX_TIME_BEFORE_UTC..=MAX_TIME_BEFORE_UTC).contains(&date) {
                return DateParse::Invalid;
            }
            return match local_zone() {
                Ok(_) => DateParse::Time(time_clip(date)),
                Err(_) => DateParse::Unsupported,
            };
        }
        Es5::Legacy => {}
    }
    if let Some(time) = parse_imf(text) {
        return DateParse::Time(time);
    }
    if text.bytes().any(|b| b.is_ascii_digit()) {
        DateParse::Unsupported
    } else {
        DateParse::Invalid
    }
}

/// What V8's `ParseES5DateTime` makes of a string.
enum Es5 {
    /// A date-only form or a form with an offset: the time value.
    Time(f64),
    /// A date-time without an offset: local time, before the zone's offset.
    Local(f64),
    /// `NaN`: V8 failed inside the time part, which ends the parse.
    Invalid,
    /// Not the ES5 form: V8's legacy parser takes over.
    Legacy,
}

/// A run of ASCII digits at `at` as V8's `DateStringTokenizer` reads it
/// (`ReadUnsignedNumeral`: leading zeros skipped, at most nine significant digits),
/// with its length in characters.
fn numeral(bytes: &[u8], at: usize) -> Option<(i64, usize)> {
    let length = bytes[at.min(bytes.len())..]
        .iter()
        .take_while(|b| b.is_ascii_digit())
        .count();
    if length == 0 {
        return None;
    }
    let mut value = 0i64;
    for &b in bytes[at..at + length]
        .iter()
        .skip_while(|&&b| b == b'0')
        .take(9)
    {
        value = value * 10 + i64::from(b - b'0');
    }
    Some((value, length))
}

/// `ReadMilliseconds`: the first three digits of the fraction.
fn milliseconds(value: i64, length: usize) -> i64 {
    match length {
        1 => value * 100,
        2 => value * 10,
        3 => value,
        _ => {
            let mut value = value;
            for _ in 3..length.min(9) {
                value /= 10;
            }
            value
        }
    }
}

/// Whether the one-letter word at `at` ends there (V8's words run over every
/// character from `A` up).
fn one_letter(bytes: &[u8], at: usize, letter: u8) -> bool {
    bytes
        .get(at)
        .is_some_and(|b| b.eq_ignore_ascii_case(&letter))
        && bytes.get(at + 1).is_none_or(|&b| b < b'A')
}

/// V8's `DateParser::ParseES5DateTime` and the time value `ParseDateTimeString` makes of
/// its fields.
fn parse_es5(text: &str) -> Es5 {
    let bytes = text.as_bytes();
    let fixed = |at: usize, length: usize| numeral(bytes, at).filter(|&(_, l)| l == length);
    let mut at;
    let year = match bytes.first() {
        Some(&sign @ (b'+' | b'-')) => {
            let Some((year, _)) = fixed(1, 6) else {
                return Es5::Legacy;
            };
            if sign == b'-' && year == 0 {
                return Es5::Legacy;
            }
            at = 7;
            if sign == b'-' { -year } else { year }
        }
        _ => {
            let Some((year, _)) = fixed(0, 4) else {
                return Es5::Legacy;
            };
            at = 4;
            year
        }
    };
    let (mut month, mut day) = (1, 1);
    if bytes.get(at) == Some(&b'-') {
        match fixed(at + 1, 2) {
            Some((m, _)) if (1..=12).contains(&m) => month = m,
            _ => return Es5::Legacy,
        }
        at += 3;
        if bytes.get(at) == Some(&b'-') {
            match fixed(at + 1, 2) {
                Some((d, _)) if (1..=31).contains(&d) => day = d,
                _ => return Es5::Legacy,
            }
            at += 3;
        }
    }
    let date = make_day(year as f64, (month - 1) as f64, day as f64);
    if at == bytes.len() {
        // A date-only form is UTC.
        return Es5::Time(time_clip(make_date(date, 0.0)));
    }
    if !one_letter(bytes, at, b't') {
        return Es5::Legacy;
    }
    at += 1;
    let Some((hour, _)) = fixed(at, 2).filter(|&(h, _)| h <= 24) else {
        return Es5::Invalid;
    };
    let hour_is_24 = hour == 24;
    at += 2;
    if bytes.get(at) != Some(&b':') {
        return Es5::Invalid;
    }
    let Some((minute, _)) = fixed(at + 1, 2).filter(|&(m, _)| m <= 59 && !(hour_is_24 && m > 0))
    else {
        return Es5::Invalid;
    };
    at += 3;
    let (mut second, mut millis) = (0, 0);
    if bytes.get(at) == Some(&b':') {
        let Some((s, _)) = fixed(at + 1, 2).filter(|&(s, _)| s <= 59 && !(hour_is_24 && s > 0))
        else {
            return Es5::Invalid;
        };
        second = s;
        at += 3;
        if bytes.get(at) == Some(&b'.') {
            let Some((fraction, length)) = numeral(bytes, at + 1) else {
                return Es5::Invalid;
            };
            if hour_is_24 && fraction > 0 {
                return Es5::Invalid;
            }
            millis = milliseconds(fraction, length);
            at += 1 + length;
        }
    }
    let mut offset = None;
    if one_letter(bytes, at, b'z') {
        offset = Some(0);
        at += 1;
    } else if let Some(&sign @ (b'+' | b'-')) = bytes.get(at) {
        let sign = if sign == b'+' { 1 } else { -1 };
        at += 1;
        let (hours, minutes) = if let Some((hhmm, _)) = fixed(at, 4) {
            at += 4;
            (hhmm / 100, hhmm % 100)
        } else {
            let Some((hours, _)) = fixed(at, 2) else {
                return Es5::Invalid;
            };
            if bytes.get(at + 2) != Some(&b':') {
                return Es5::Invalid;
            }
            let Some((minutes, _)) = fixed(at + 3, 2) else {
                return Es5::Invalid;
            };
            at += 5;
            (hours, minutes)
        };
        if hours > 23 || minutes > 59 {
            return Es5::Invalid;
        }
        offset = Some(sign * (hours * 3600 + minutes * 60));
    }
    if at != bytes.len() {
        return Es5::Invalid;
    }
    let time = make_time(hour as f64, minute as f64, second as f64, millis as f64);
    let local = make_date(date, time);
    match offset {
        None => Es5::Local(local),
        Some(seconds) => {
            let time = local - seconds as f64 * 1000.0;
            if !(-MAX_TIME..=MAX_TIME).contains(&time) {
                return Es5::Invalid;
            }
            Es5::Time(time_clip(time))
        }
    }
}

/// `[Sun, ]06 Nov 1994 08:49:37 GMT`, the month and zone in any case, the seconds
/// optional.
fn parse_imf(text: &str) -> Option<f64> {
    let mut words: Vec<&str> = text.split(' ').filter(|w| !w.is_empty()).collect();
    if words.len() == 6 {
        let weekday = words.remove(0);
        let name = weekday.strip_suffix(',').unwrap_or(weekday);
        let known = name.len() >= 3
            && name.bytes().all(|b| b.is_ascii_alphabetic())
            && DAYS.iter().any(|d| d.eq_ignore_ascii_case(&name[..3]));
        if !known {
            return None;
        }
    }
    let [day, month, year, time, zone] = words.as_slice() else {
        return None;
    };
    if !["GMT", "UTC", "UT", "Z"]
        .iter()
        .any(|z| z.eq_ignore_ascii_case(zone))
    {
        return None;
    }
    let day = digits(day, 1, 2)?;
    let month = MONTHS.iter().position(|m| m.eq_ignore_ascii_case(month))? as u32 + 1;
    let year = digits(year, 4, 4)?;
    let (hour, minute, second) = clock(time)?;
    time_value(i64::from(year), month, day, hour, minute, second, 0)
}

/// `HH:MM` or `HH:MM:SS`.
fn clock(text: &str) -> Option<(u32, u32, u32)> {
    let mut parts = text.split(':');
    let hour = digits(parts.next()?, 2, 2)?;
    let minute = digits(parts.next()?, 2, 2)?;
    let second = match parts.next() {
        Some(second) => digits(second, 2, 2)?,
        None => 0,
    };
    if parts.next().is_some() || hour > 23 || minute > 59 || second > 59 {
        return None;
    }
    Some((hour, minute, second))
}

fn digits(text: &str, min: usize, max: usize) -> Option<u32> {
    if text.len() < min || text.len() > max || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

fn time_value(
    year: i64,
    month: u32,
    day: u32,
    hour: u32,
    minute: u32,
    second: u32,
    millis: u32,
) -> Option<f64> {
    if !(1..=12).contains(&month) || day == 0 || day > days_in_month(year, month) {
        return None;
    }
    let days = days_from_civil(year, month, day);
    let ms = days * MS_PER_DAY
        + i64::from(hour) * 3_600_000
        + i64::from(minute) * 60_000
        + i64::from(second) * 1000
        + i64::from(millis);
    Some(ms as f64)
}

fn days_in_month(year: i64, month: u32) -> u32 {
    match month {
        2 if (year % 4 == 0 && year % 100 != 0) || year % 400 == 0 => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// Days since 1970-01-01 of a proleptic Gregorian date (Howard Hinnant's algorithm).
fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year.rem_euclid(400);
    let month_index = i64::from((month + 9) % 12);
    let day_of_year = (153 * month_index + 2) / 5 + i64::from(day) - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// The date of a day since 1970-01-01.
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = (day_of_year - (153 * month_index + 2) / 5 + 1) as u32;
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    } as u32;
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

/// `kMaxTimeInMs`: the largest time value (100,000,000 days).
pub const MAX_TIME: f64 = 8.64e15;
/// `kMaxTimeBeforeUTCInMs`: a local time may be ten days further out.
const MAX_TIME_BEFORE_UTC: f64 = MAX_TIME + 864_000_000.0;
const MS_PER_DAY_F: f64 = 86_400_000.0;

/// `DoubleToInteger`: `NaN` is 0, infinities stay, anything else is truncated (`-0`
/// becomes `+0`).
fn integer(x: f64) -> f64 {
    if x.is_nan() {
        0.0
    } else if x.is_infinite() {
        x
    } else {
        x.trunc() + 0.0
    }
}

/// `DateCache::TimeClip`
pub fn time_clip(time: f64) -> f64 {
    if (-MAX_TIME..=MAX_TIME).contains(&time) {
        integer(time)
    } else {
        f64::NAN
    }
}

/// V8's `MakeTime`.
pub fn make_time(hour: f64, minute: f64, second: f64, millis: f64) -> f64 {
    if !(hour.is_finite() && minute.is_finite() && second.is_finite() && millis.is_finite()) {
        return f64::NAN;
    }
    integer(hour) * 3_600_000.0
        + integer(minute) * 60_000.0
        + integer(second) * 1000.0
        + integer(millis)
}

/// V8's `MakeDay`: the year and month must lie in its ranges, and are truncated toward
/// zero as `FastD2I` does; the month carries into the year with C's integer division.
pub fn make_day(year: f64, month: f64, date: f64) -> f64 {
    const YEARS: f64 = 1_000_000.0;
    const MONTHS: f64 = 10_000_000.0;
    if !((-YEARS..=YEARS).contains(&year)
        && (-MONTHS..=MONTHS).contains(&month)
        && date.is_finite())
    {
        return f64::NAN;
    }
    let mut y = year as i64;
    let mut m = month as i64;
    y += m / 12;
    m %= 12;
    if m < 0 {
        m += 12;
        y -= 1;
    }
    const YEAR_DELTA: i64 = 399_999;
    const BASE_DAY: i64 = 365 * (1970 + YEAR_DELTA) + (1970 + YEAR_DELTA) / 4
        - (1970 + YEAR_DELTA) / 100
        + (1970 + YEAR_DELTA) / 400;
    let mut day_from_year = 365 * (y + YEAR_DELTA) + (y + YEAR_DELTA) / 4 - (y + YEAR_DELTA) / 100
        + (y + YEAR_DELTA) / 400
        - BASE_DAY;
    const COMMON: [i64; 12] = [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334];
    const LEAP: [i64; 12] = [0, 31, 60, 91, 121, 152, 182, 213, 244, 274, 305, 335];
    let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    day_from_year += if leap { LEAP } else { COMMON }[m as usize];
    (day_from_year - 1) as f64 + integer(date)
}

/// V8's `MakeDate`.
pub fn make_date(day: f64, time: f64) -> f64 {
    if !(day.is_finite() && time.is_finite()) {
        return f64::NAN;
    }
    time + day * MS_PER_DAY_F
}

/// The parts of a (valid) time value: year, month (0-based), date, weekday (0 is
/// Sunday), hours, minutes, seconds, milliseconds.
#[derive(Clone, Copy, Debug)]
pub struct Fields {
    pub year: i64,
    pub month: i64,
    pub date: i64,
    pub weekday: i64,
    pub hour: i64,
    pub minute: i64,
    pub second: i64,
    pub millis: i64,
    /// Days since the epoch and milliseconds into the day (`DaysFromTime`, `TimeInDay`).
    pub days: i64,
    pub in_day: i64,
}

pub fn fields(time: f64) -> Fields {
    let ms = time as i64;
    let days = ms.div_euclid(MS_PER_DAY);
    let in_day = ms.rem_euclid(MS_PER_DAY);
    let (year, month, date) = civil_from_days(days);
    Fields {
        year,
        month: i64::from(month) - 1,
        date: i64::from(date),
        weekday: (days + 4).rem_euclid(7),
        hour: in_day / 3_600_000,
        minute: in_day / 60_000 % 60,
        second: in_day / 1000 % 60,
        millis: in_day % 1000,
        days,
        in_day,
    }
}

const CUT: &str = "Coordinated Universal Time";
const GMT: &str = "Greenwich Mean Time";
/// Zone names Node 26 (ICU 79) reads as UTC, with the name `toString()` shows.
const UTC_ZONES: &[(&str, &str)] = &[
    ("UTC", CUT),
    ("Etc/UTC", CUT),
    ("Universal", CUT),
    ("Etc/Universal", CUT),
    ("Zulu", CUT),
    ("Etc/Zulu", CUT),
    ("UCT", CUT),
    (":UTC", CUT),
    ("GMT", GMT),
    ("Etc/GMT", GMT),
    ("GMT0", GMT),
];

/// The process's time zone as Node reads it, when it is UTC: the name `toString()`
/// prints. Node (ICU) reads `TZ` (`process.env.TZ`, which a config module may set),
/// else the zone `/etc/localtime` links to. Any other zone is refused: its offsets need
/// tz data of the version Node's ICU has.
pub fn local_zone() -> Result<&'static str, Thrown> {
    let (name, source) = match crate::env::var("TZ") {
        Some(name) => (name, "TZ"),
        None => (
            std::fs::read_link("/etc/localtime")
                .ok()
                .and_then(|target| {
                    let target = target.to_string_lossy().into_owned();
                    target
                        .rsplit_once("zoneinfo/")
                        .map(|(_, zone)| zone.to_owned())
                })
                .unwrap_or_default(),
            "/etc/localtime",
        ),
    };
    if let Some((_, long)) = UTC_ZONES.iter().find(|(zone, _)| *zone == name) {
        return Ok(long);
    }
    Err(Thrown::unsupported(format!(
        "local time of a `Date` in the time zone {} ({source}; only UTC is reproduced, e.g. TZ=UTC)",
        if name.is_empty() {
            "of this machine".to_owned()
        } else {
            format!("`{name}`")
        }
    )))
}

/// `LocalTime(t)`: `t` itself, in the only zone reproduced.
pub fn local_time(time: f64) -> Result<f64, Thrown> {
    local_zone().map(|_| time)
}

fn signed_year(year: i64, width: usize) -> String {
    if year < 0 {
        format!("-{:0width$}", -year, width = width)
    } else {
        format!("{year:0width$}", width = width)
    }
}

/// `toISOString()` of a valid time value.
pub fn iso_string(time: f64) -> String {
    inspect(time)
}

/// `toString()` (`date: true, time: true`), `toDateString()` and `toTimeString()` in
/// the local zone (UTC only; see [`local_zone`]).
pub fn local_string(time: f64, date: bool, clock: bool) -> Result<String, Thrown> {
    if time.is_nan() {
        return Ok("Invalid Date".to_owned());
    }
    let zone = local_zone()?;
    let f = fields(time);
    let mut out = String::new();
    if date {
        out.push_str(&format!(
            "{} {} {:02} {}",
            DAYS[f.weekday as usize],
            MONTHS[f.month as usize],
            f.date,
            signed_year(f.year, 4)
        ));
    }
    if clock {
        if date {
            out.push(' ');
        }
        out.push_str(&format!(
            "{:02}:{:02}:{:02} GMT+0000 ({zone})",
            f.hour, f.minute, f.second
        ));
    }
    Ok(out)
}

/// `Date.parse(text)` for translated code: the time value, or a refusal naming why it
/// is not reproduced (a local time outside UTC, a form of V8's legacy parser).
pub fn parse_value(text: &str) -> Result<f64, Thrown> {
    match parse(text) {
        DateParse::Time(time) => Ok(time),
        DateParse::Invalid => Ok(f64::NAN),
        DateParse::Unsupported => {
            if let Es5::Local(_) = parse_es5(text) {
                local_zone()?;
            }
            Err(Thrown::unsupported(format!(
                "reading the date {text:?}: V8 reads it with its legacy date parser, which is reproduced only for ISO 8601 and IMF-fixdate (`Thu, 01 Jan 1970 00:00:00 GMT`) strings"
            )))
        }
    }
}

fn arg(args: &[Value], index: usize) -> Value {
    args.get(index).cloned().unwrap_or(Value::Undefined)
}

fn number(args: &[Value], index: usize) -> Result<f64, Thrown> {
    Ok(arg(args, index).to_number()?)
}

/// The current time value (`JSDate::CurrentTimeValue`).
pub fn now() -> f64 {
    match std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH) {
        Ok(since) => since.as_millis() as f64,
        Err(before) => -(before.duration().as_millis() as f64),
    }
}

/// A year of `new Date(y, m, ...)` and `Date.UTC(y, ...)`: 0 to 99 mean 1900 to 1999.
fn full_year(year: f64) -> f64 {
    if year.is_nan() {
        return year;
    }
    let y = integer(year);
    if (0.0..=99.0).contains(&y) {
        1900.0 + y
    } else {
        year
    }
}

/// `SetLocalDateValue`: a local time value made UTC (in the only zone reproduced).
fn from_local(time: f64) -> Result<f64, Thrown> {
    if !(-MAX_TIME_BEFORE_UTC..=MAX_TIME_BEFORE_UTC).contains(&time) {
        return Ok(f64::NAN);
    }
    local_zone()?;
    Ok(time_clip((time as i64) as f64))
}

/// `new Date(...args)` (`DateConstructor`).
pub fn construct(args: &[Value]) -> Result<Value, Thrown> {
    let time = match args {
        [] => now(),
        [value] => match value.date_value() {
            Some(time) => time,
            None => match value.to_primitive()? {
                Value::String(text) => parse_value(&text.to_string_lossy())?,
                primitive => primitive.to_number()?,
            },
        },
        _ => {
            let year = number(args, 0)?;
            let month = number(args, 1)?;
            let mut parts = [1.0, 0.0, 0.0, 0.0, 0.0];
            for (i, part) in parts.iter_mut().enumerate() {
                if i + 2 < args.len() {
                    *part = number(args, i + 2)?;
                }
            }
            let [date, hours, minutes, seconds, millis] = parts;
            let day = make_day(full_year(year), month, date);
            from_local(make_date(day, make_time(hours, minutes, seconds, millis)))?
        }
    };
    Ok(Value::date(time_clip(time)))
}

/// `Date.UTC(...args)`
pub fn utc(args: &[Value]) -> Result<Value, Thrown> {
    let mut parts = [f64::NAN, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0];
    for (i, part) in parts.iter_mut().enumerate() {
        if i < args.len() {
            *part = number(args, i)?;
        }
    }
    let [year, month, date, hours, minutes, seconds, millis] = parts;
    let day = make_day(full_year(year), month, date);
    Ok(Value::Number(time_clip(make_date(
        day,
        make_time(hours, minutes, seconds, millis),
    ))))
}

/// The fields a setter starts from: of the local time (`local`) or of UTC.
fn start(time: f64, local: bool) -> Result<Fields, Thrown> {
    if local {
        local_time(time)?;
    }
    Ok(fields(time))
}

/// A setter's result: `TimeClip` for the UTC setters, `SetLocalDateValue` for the local
/// ones.
fn finish(time: f64, local: bool) -> Result<f64, Thrown> {
    if local {
        from_local(time)
    } else {
        Ok(time_clip(time))
    }
}

/// A method of `Date.prototype` called on the `Date` `object` (V8's builtins-date.cc).
/// `None` for a name that is no such method.
pub fn method(name: &str, this: &Value, args: &[Value]) -> Result<Option<Value>, Thrown> {
    let Value::Object(object) = this else {
        return Ok(None);
    };
    let Some(time) = this.date_value() else {
        return Ok(None);
    };
    let (base, local) = match name
        .strip_prefix("getUTC")
        .or_else(|| name.strip_prefix("setUTC"))
    {
        Some(rest) => (format!("{}{rest}", &name[..3]), false),
        None => (name.to_owned(), true),
    };
    let getter = |part: fn(&Fields) -> i64| -> Result<Option<Value>, Thrown> {
        if time.is_nan() {
            return Ok(Some(Value::Number(f64::NAN)));
        }
        Ok(Some(Value::Number(part(&start(time, local)?) as f64)))
    };
    let set = |time: f64| -> Result<Option<Value>, Thrown> {
        object.borrow().set_date_value(time);
        Ok(Some(Value::Number(time)))
    };
    match base.as_str() {
        "getTime" | "valueOf" => Ok(Some(Value::Number(time))),
        "getFullYear" => getter(|f| f.year),
        "getMonth" => getter(|f| f.month),
        "getDate" => getter(|f| f.date),
        "getDay" => getter(|f| f.weekday),
        "getHours" => getter(|f| f.hour),
        "getMinutes" => getter(|f| f.minute),
        "getSeconds" => getter(|f| f.second),
        "getMilliseconds" => getter(|f| f.millis),
        "getTimezoneOffset" => {
            if !time.is_nan() {
                local_zone()?;
            }
            Ok(Some(Value::Number(if time.is_nan() {
                f64::NAN
            } else {
                0.0
            })))
        }
        "toISOString" => {
            if time.is_nan() {
                return Err(Thrown::exact_error("RangeError: Invalid time value"));
            }
            Ok(Some(Value::str(&iso_string(time))))
        }
        "toJSON" => Ok(Some(if time.is_finite() {
            Value::str(&iso_string(time))
        } else {
            Value::Null
        })),
        "toUTCString" => Ok(Some(Value::str(&utc_string(time)))),
        "toString" => Ok(Some(Value::str(&local_string(time, true, true)?))),
        "toDateString" => Ok(Some(Value::str(&local_string(time, true, false)?))),
        "toTimeString" => Ok(Some(Value::str(&local_string(time, false, true)?))),
        "setTime" => set(time_clip(number(args, 0)?)),
        "setMilliseconds" | "setSeconds" | "setMinutes" | "setHours" => {
            // The first argument is converted first; the others only for a valid date.
            let first = number(args, 0)?;
            if time.is_nan() {
                return set(f64::NAN);
            }
            let f = start(time, local)?;
            let mut clock = [
                (f.in_day / 3_600_000) as f64,
                ((f.in_day / 60_000) % 60) as f64,
                ((f.in_day / 1000) % 60) as f64,
                (f.in_day % 1000) as f64,
            ];
            let from = match base.as_str() {
                "setHours" => 0,
                "setMinutes" => 1,
                "setSeconds" => 2,
                _ => 3,
            };
            clock[from] = first;
            for (i, slot) in clock.iter_mut().enumerate().skip(from + 1) {
                if i - from < args.len() {
                    *slot = number(args, i - from)?;
                }
            }
            let [h, m, s, ms] = clock;
            set(finish(
                make_date(f.days as f64, make_time(h, m, s, ms)),
                local,
            )?)
        }
        "setDate" => {
            let date = number(args, 0)?;
            if time.is_nan() {
                return set(f64::NAN);
            }
            let f = start(time, local)?;
            let day = make_day(f.year as f64, f.month as f64, date);
            set(finish(make_date(day, f.in_day as f64), local)?)
        }
        "setMonth" => {
            let month = number(args, 0)?;
            if time.is_nan() {
                return set(f64::NAN);
            }
            let f = start(time, local)?;
            let date = if args.len() >= 2 {
                number(args, 1)?
            } else {
                f.date as f64
            };
            let day = make_day(f.year as f64, month, date);
            set(finish(make_date(day, f.in_day as f64), local)?)
        }
        "setFullYear" => {
            let year = number(args, 0)?;
            let (mut month, mut date, mut in_day) = (0.0, 1.0, 0.0);
            if !time.is_nan() {
                let f = start(time, local)?;
                (month, date, in_day) = (f.month as f64, f.date as f64, f.in_day as f64);
            }
            if args.len() >= 2 {
                month = number(args, 1)?;
                if args.len() >= 3 {
                    date = number(args, 2)?;
                }
            }
            set(finish(
                make_date(make_day(year, month, date), in_day),
                local,
            )?)
        }
        _ => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_inspect_like_node() {
        // `util.inspect(new Date(ms))` in Node 26.
        for (ms, node) in [
            (0.0, "1970-01-01T00:00:00.000Z"),
            (-1.0, "1969-12-31T23:59:59.999Z"),
            (1.9, "1970-01-01T00:00:00.001Z"),
            (-1.5, "1969-12-31T23:59:59.999Z"),
            (8.64e15, "+275760-09-13T00:00:00.000Z"),
            (-8.64e15, "-271821-04-20T00:00:00.000Z"),
            (8.64e15 + 1.0, "Invalid Date"),
            (253_402_300_800_000.0, "+010000-01-01T00:00:00.000Z"),
            (-62_198_755_200_000.0, "-000001-01-01T00:00:00.000Z"),
            (f64::NAN, "Invalid Date"),
            (1_600_000_600_000.0, "2020-09-13T12:36:40.000Z"),
        ] {
            assert_eq!(inspect(ms), node, "{ms}");
        }
    }

    #[test]
    fn utc_strings() {
        assert_eq!(utc_string(0.0), "Thu, 01 Jan 1970 00:00:00 GMT");
        assert_eq!(
            utc_string(1_796_953_744_369.0),
            "Fri, 11 Dec 2026 01:49:04 GMT"
        );
        assert_eq!(
            utc_string(951_782_400_000.0),
            "Tue, 29 Feb 2000 00:00:00 GMT"
        );
        assert_eq!(utc_string(-1.0), "Wed, 31 Dec 1969 23:59:59 GMT");
        assert_eq!(utc_string(f64::NAN), "Invalid Date");
    }

    #[test]
    fn http_dates() {
        assert_eq!(
            parse("Sat, 12 Dec 2026 01:49:04 GMT"),
            DateParse::Time(1_797_040_144_000.0)
        );
        assert_eq!(
            parse("12 dec 2026 01:49 utc"),
            DateParse::Time(1_797_040_140_000.0)
        );
        assert_eq!(parse("1970-01-02"), DateParse::Time(86_400_000.0));
        assert_eq!(parse("1970-01-01T00:00:01.500Z"), DateParse::Time(1500.0));
        assert_eq!(parse("garbage"), DateParse::Invalid);
        assert_eq!(parse(""), DateParse::Invalid);
        assert_eq!(parse("Sun Nov  6 08:49:37 1994"), DateParse::Unsupported);
        assert_eq!(parse("31 Feb 2026 00:00:00 GMT"), DateParse::Unsupported);
    }
}
