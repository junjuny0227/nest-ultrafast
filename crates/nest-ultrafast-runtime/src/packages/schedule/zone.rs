//! The zones of cron jobs: luxon 3.7's zones as cron 4.4.0 makes them, and the two pieces
//! of luxon's arithmetic cron needs — the offset of a zone at an instant
//! (`Zone#offset(ts)`), and the resolution of a wall-clock time to an instant
//! (`fixOffset` in `src/datetime.js`), which decides ambiguous and missing local times.
//!
//! Where luxon asks ICU (`Intl.DateTimeFormat`) for an offset, this module reads the IANA
//! time zone database bundled by jiff-tzdb: the same tz release as the oracle Node's ICU
//! (`process.versions.tz`, checked by `tests/cron.rs` with every bundled zone's offsets).
//!
//! The zone sources (cron `time.js:16-32` and `sendAt`, luxon `normalizeZone`):
//!
//! - a `timeZone` option: `"local"`/`"system"`/`"default"` = the process zone;
//!   `"utc"`/`"gmt"` and `UTC±h[:mm]` (any case) = fixed offsets; any other name is an
//!   IANA zone, valid when ICU knows it (ASCII case-insensitively); an empty name is no
//!   zone at all, which cron runs in UTC;
//! - a `utcOffset` option in minutes: the zone `UTC±hh:mm` cron spells from it;
//! - neither: the process zone (`Intl.DateTimeFormat().resolvedOptions().timeZone`).
//!
//! Errors are strings. [`INVALID_TIMEZONE`] and [`INVALID_UTC_OFFSET`] are cron's own
//! messages (exactly); any other text is a refusal: a zone Node would accept but whose
//! offsets this runtime does not reproduce (ICU's legacy ids such as `PST`, offset ids such
//! as `+09:00`, a process zone it cannot name).

use jiff::{Timestamp, tz::TimeZone};

use crate::js::{JsString, Value, string_methods::change_case};

/// The message of the `CronError` cron throws for a `timeZone` ICU does not know.
pub const INVALID_TIMEZONE: &str = "Invalid timezone.";

/// The message of the `CronError` cron's `sendAt()` throws for a `utcOffset` it cannot
/// spell as a luxon zone.
pub const INVALID_UTC_OFFSET: &str = "ERROR: You specified an invalid UTC offset.";

/// Zone ids that Node's ICU (78.3, tz 2026e) accepts but the IANA database does not have
/// (lower-case; ICU compares ASCII case-insensitively): ICU's Java-era three-letter ids,
/// its `SystemV/` zones and two names tzdb dropped. Found by testing every id string in the
/// ICU data of Node 22.24.0 and 26.15.0 with `Intl.DateTimeFormat` (the same set in both).
const ICU_ONLY: &[&str] = &[
    "act",
    "aet",
    "agt",
    "art",
    "ast",
    "bet",
    "bst",
    "canada/east-saskatchewan",
    "cat",
    "cnt",
    "cst",
    "ctt",
    "eat",
    "ect",
    "iet",
    "ist",
    "jst",
    "mit",
    "net",
    "nst",
    "plt",
    "pnt",
    "prt",
    "pst",
    "sst",
    "systemv/ast4",
    "systemv/ast4adt",
    "systemv/cst6",
    "systemv/cst6cdt",
    "systemv/est5",
    "systemv/est5edt",
    "systemv/hst10",
    "systemv/mst7",
    "systemv/mst7mdt",
    "systemv/pst8",
    "systemv/pst8pdt",
    "systemv/yst9",
    "systemv/yst9ydt",
    "us/pacific-new",
    "vst",
];

/// Bundled zones ICU rejects (lower-case): cron says [`INVALID_TIMEZONE`] for them.
const ICU_REJECTS: &[&str] = &["factory"];

/// The zone a cron job's wall clock is in.
#[derive(Debug, Clone, PartialEq)]
pub struct Zone {
    kind: Kind,
}

#[derive(Debug, Clone, PartialEq)]
enum Kind {
    /// luxon's `FixedOffsetZone`: minutes east of UTC.
    Fixed(f64),
    /// luxon's `IANAZone` (and `SystemZone`): offsets from the bundled tz data.
    Iana(TimeZone),
}

/// The version of the bundled IANA time zone database (`2026e`), which must equal the
/// oracle Node's `process.versions.tz`.
pub fn tzdata_version() -> Option<&'static str> {
    jiff_tzdb::VERSION
}

/// A zone ICU accepts that this runtime does not reproduce.
fn refused(what: &str) -> String {
    format!(
        "nest-ultrafast does not reproduce the time zone {what} for @nestjs/schedule: only the \
         zones of the IANA time zone database ({}) and UTC offsets are reproduced",
        tzdata_version().unwrap_or("bundled")
    )
}

/// `s.toLowerCase()`, with JavaScript's (ICU's) full case mappings.
fn js_lower(s: &str) -> String {
    match change_case(&JsString::from(s), false) {
        Value::String(lower) => lower.to_string_lossy(),
        _ => s.to_lowercase(),
    }
}

/// The bundled zone named exactly `name` (ASCII case-insensitively, as ICU compares).
fn bundled(name: &str) -> Option<(&'static str, TimeZone)> {
    let (canonical, data) = jiff_tzdb::get(name)?;
    TimeZone::tzif(canonical, data)
        .ok()
        .map(|tz| (canonical, tz))
}

impl Zone {
    fn fixed(minutes: f64) -> Zone {
        Zone {
            kind: Kind::Fixed(minutes),
        }
    }

    /// UTC (luxon's `FixedOffsetZone.utcInstance`).
    pub fn utc() -> Zone {
        Zone::fixed(0.0)
    }

    /// The process's zone, as Node's ICU reads it: `TZ` (`process.env.TZ`, one leading `:`
    /// allowed), else the zone `/etc/localtime` links to. Only a name the bundled database
    /// has, spelled exactly, is reproduced; anything else is a refusal, since ICU's reading
    /// of it varies (Node 26 runs `TZ=asia/seoul` at +09:00 while `Intl` names no zone,
    /// which makes cron run its jobs in UTC; an unknown name runs at +00:00).
    pub fn system() -> Result<Zone, String> {
        let (name, source) = match crate::env::var("TZ") {
            Some(tz) => (tz.strip_prefix(':').unwrap_or(&tz).to_owned(), "TZ"),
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
        match bundled(&name) {
            Some((canonical, tz))
                if canonical == name && !ICU_REJECTS.contains(&name.to_lowercase().as_str()) =>
            {
                Ok(Zone {
                    kind: Kind::Iana(tz),
                })
            }
            _ => Err(refused(&if name.is_empty() {
                format!("of this machine ({source})")
            } else {
                format!("`{name}` ({source}; set TZ to an IANA zone name such as UTC)")
            })),
        }
    }

    /// A `timeZone` option, as written: the zone, or the message of the error cron throws
    /// for it ([`INVALID_TIMEZONE`]), or a refusal.
    pub fn named(name: &str) -> Result<Zone, String> {
        // `if (timeZone)` in cron's constructor and `sendAt()`: an empty name is no zone,
        // and the start stays luxon's `DateTime.utc()`.
        if name.is_empty() {
            return Ok(Zone::fixed(0.0));
        }
        let lowered = js_lower(name);
        match lowered.as_str() {
            "default" | "local" | "system" => return Zone::system(),
            "utc" | "gmt" => return Ok(Zone::fixed(0.0)),
            _ => {}
        }
        if let Some(minutes) = parse_specifier(&lowered) {
            return Ok(Zone::fixed(minutes));
        }
        // luxon's `IANAZone`: valid when `new Intl.DateTimeFormat('en-US', { timeZone })`
        // accepts the name.
        if name.starts_with(['+', '-']) {
            return Err(refused(&format!(
                "`{name}` (an offset identifier; use utcOffset)"
            )));
        }
        let ascii = name.to_ascii_lowercase();
        if ICU_REJECTS.contains(&ascii.as_str()) {
            return Err(INVALID_TIMEZONE.to_owned());
        }
        if let Some((_, tz)) = bundled(name) {
            return Ok(Zone {
                kind: Kind::Iana(tz),
            });
        }
        if ICU_ONLY.contains(&ascii.as_str()) {
            return Err(refused(&format!("`{name}` (an id only ICU has)")));
        }
        Err(INVALID_TIMEZONE.to_owned())
    }

    /// A `utcOffset` option in minutes: luxon's zone `UTC±hh:mm` as cron spells it in
    /// `sendAt()` (`time.js:67-78`), or [`INVALID_UTC_OFFSET`] when that string is no
    /// fixed-offset zone (not an integer, or 100 hours or more).
    pub fn utc_offset(minutes: f64) -> Result<Zone, String> {
        let hours = (minutes / 60.0).trunc();
        if !minutes.is_finite() || minutes.fract() != 0.0 || hours.abs() > 99.0 {
            return Err(INVALID_UTC_OFFSET.to_owned());
        }
        // `-0` is spelled `UTC+00:00`.
        Ok(Zone::fixed(minutes + 0.0))
    }

    /// luxon's `zone.offset(ts)`: the offset in minutes east of UTC at the instant `ts`
    /// (epoch milliseconds). An IANA zone's offset is that of the instant's second, as
    /// luxon reads it back from `Intl` (`(asUTC - asTS) / 60000`, NaN out of range).
    pub fn offset_at(&self, ts: f64) -> f64 {
        match &self.kind {
            Kind::Fixed(minutes) => *minutes,
            Kind::Iana(tz) => {
                if !ts.is_finite() {
                    return f64::NAN;
                }
                let second = (ts / 1000.0).floor() * 1000.0;
                match Timestamp::from_millisecond(second as i64) {
                    Ok(at) => f64::from(tz.to_offset(at).seconds()) / 60.0,
                    Err(_) => f64::NAN,
                }
            }
        }
    }

    /// luxon's `fixOffset(localTS, o, tz)`: the instant of the wall-clock time `local`
    /// (epoch milliseconds of the same fields in UTC), starting from the guess `guess`
    /// (minutes), and the offset luxon gives the result. An ambiguous time resolves to
    /// the side the guess points at; a missing one moves forward by the gap.
    pub fn resolve(&self, local: f64, guess: f64) -> (f64, f64) {
        let mut utc_guess = local - guess * 60.0 * 1000.0;
        let o2 = self.offset_at(utc_guess);
        if guess == o2 {
            return (utc_guess, guess);
        }
        utc_guess -= (o2 - guess) * 60.0 * 1000.0;
        let o3 = self.offset_at(utc_guess);
        if o2 == o3 {
            return (utc_guess, o2);
        }
        (local - js_min(o2, o3) * 60.0 * 1000.0, js_max(o2, o3))
    }
}

/// `Math.min` of two numbers (NaN wins).
fn js_min(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else {
        a.min(b)
    }
}

/// `Math.max` of two numbers (NaN wins).
fn js_max(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else {
        a.max(b)
    }
}

/// luxon's `FixedOffsetZone.parseSpecifier` of a lower-cased name:
/// `/^utc(?:([+-]\d{1,2})(?::(\d{2}))?)?$/i`, then `signedOffset(hours, minutes)`.
fn parse_specifier(lowered: &str) -> Option<f64> {
    let rest = lowered.strip_prefix("utc")?;
    if rest.is_empty() {
        return Some(0.0);
    }
    let bytes = rest.as_bytes();
    if !matches!(bytes[0], b'+' | b'-') {
        return None;
    }
    let digits = bytes[1..].iter().take_while(|b| b.is_ascii_digit()).count();
    if !(1..=2).contains(&digits) {
        return None;
    }
    let hours = &rest[..1 + digits];
    let tail = &rest[1 + digits..];
    let minutes = match tail.as_bytes() {
        [] => None,
        [b':', m1, m2] if m1.is_ascii_digit() && m2.is_ascii_digit() => Some(&tail[1..]),
        _ => return None,
    };
    // `parseInt(offHourStr, 10)`: `-0` keeps its sign, which picks the minutes' sign.
    let negative = hours.starts_with('-');
    let magnitude: f64 = hours[1..].parse().ok()?;
    let off_hour = if negative { -magnitude } else { magnitude };
    let off_min: f64 = minutes.map_or(0.0, |m| m.parse().unwrap_or(0.0));
    let signed_min = if negative { -off_min } else { off_min };
    Some(off_hour * 60.0 + signed_min)
}
