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
//! A [`Zone`] also keeps what luxon keeps of it beyond its offsets, since a `DateTime`
//! shows it: whether it is a fixed offset (`toISO()` ends with `Z` only for a fixed zero
//! offset: `UTC`, not `Etc/UTC`), and the name an IANA zone was given (`zoneName`, as
//! written) or the minutes of a fixed one (`fixed`), which cron's 8-year error quotes.
//!
//! Errors are strings. [`INVALID_TIMEZONE`] and [`INVALID_UTC_OFFSET`] are cron's own
//! messages (exactly); any other text is a refusal: a zone Node would accept but whose
//! offsets this runtime does not reproduce (ICU's legacy ids such as `PST`, offset ids such
//! as `+09:00`, a process zone it cannot name).

use std::{
    collections::BTreeMap,
    sync::{Mutex, PoisonError},
};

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

/// The names Node's ICU gives the process zone (`Intl.DateTimeFormat().resolvedOptions()
/// .timeZone`) when `TZ` is a bundled name it spells differently (ICU's canonical ids:
/// `Asia/Kolkata` -> `Asia/Calcutta`, the UTC aliases -> `UTC`, `GMT` -> `+00:00`), sorted.
/// Every other bundled name is reported as written. Found by setting `TZ` to every bundled
/// name in Node 22.24.0 and 26.15.0 (ICU 78.3, the same answers); `tests/cron.rs` checks it.
const INTL_NAMES: &[(&str, &str)] = &[
    ("Africa/Asmara", "Africa/Asmera"),
    ("Africa/Timbuktu", "Africa/Bamako"),
    ("America/Argentina/Buenos_Aires", "America/Buenos_Aires"),
    ("America/Argentina/Catamarca", "America/Catamarca"),
    ("America/Argentina/ComodRivadavia", "America/Catamarca"),
    ("America/Argentina/Cordoba", "America/Cordoba"),
    ("America/Argentina/Jujuy", "America/Jujuy"),
    ("America/Argentina/Mendoza", "America/Mendoza"),
    ("America/Atikokan", "America/Coral_Harbour"),
    ("America/Atka", "America/Adak"),
    ("America/Ensenada", "America/Tijuana"),
    ("America/Fort_Wayne", "America/Indianapolis"),
    ("America/Indiana/Indianapolis", "America/Indianapolis"),
    ("America/Kentucky/Louisville", "America/Louisville"),
    ("America/Knox_IN", "America/Indiana/Knox"),
    ("America/Montreal", "America/Toronto"),
    ("America/Nipigon", "America/Toronto"),
    ("America/Nuuk", "America/Godthab"),
    ("America/Pangnirtung", "America/Iqaluit"),
    ("America/Porto_Acre", "America/Rio_Branco"),
    ("America/Rainy_River", "America/Winnipeg"),
    ("America/Rosario", "America/Cordoba"),
    ("America/Santa_Isabel", "America/Tijuana"),
    ("America/Shiprock", "America/Denver"),
    ("America/Thunder_Bay", "America/Toronto"),
    ("America/Virgin", "America/St_Thomas"),
    ("America/Yellowknife", "America/Edmonton"),
    ("Antarctica/South_Pole", "Antarctica/McMurdo"),
    ("Asia/Ashkhabad", "Asia/Ashgabat"),
    ("Asia/Choibalsan", "Asia/Ulaanbaatar"),
    ("Asia/Chongqing", "Asia/Shanghai"),
    ("Asia/Chungking", "Asia/Shanghai"),
    ("Asia/Dacca", "Asia/Dhaka"),
    ("Asia/Harbin", "Asia/Shanghai"),
    ("Asia/Ho_Chi_Minh", "Asia/Saigon"),
    ("Asia/Istanbul", "Europe/Istanbul"),
    ("Asia/Kashgar", "Asia/Urumqi"),
    ("Asia/Kathmandu", "Asia/Katmandu"),
    ("Asia/Kolkata", "Asia/Calcutta"),
    ("Asia/Macao", "Asia/Macau"),
    ("Asia/Tel_Aviv", "Asia/Jerusalem"),
    ("Asia/Thimbu", "Asia/Thimphu"),
    ("Asia/Ujung_Pandang", "Asia/Makassar"),
    ("Asia/Ulan_Bator", "Asia/Ulaanbaatar"),
    ("Asia/Yangon", "Asia/Rangoon"),
    ("Atlantic/Faroe", "Atlantic/Faeroe"),
    ("Atlantic/Jan_Mayen", "Arctic/Longyearbyen"),
    ("Australia/ACT", "Australia/Sydney"),
    ("Australia/Canberra", "Australia/Sydney"),
    ("Australia/Currie", "Australia/Hobart"),
    ("Australia/LHI", "Australia/Lord_Howe"),
    ("Australia/NSW", "Australia/Sydney"),
    ("Australia/North", "Australia/Darwin"),
    ("Australia/Queensland", "Australia/Brisbane"),
    ("Australia/South", "Australia/Adelaide"),
    ("Australia/Tasmania", "Australia/Hobart"),
    ("Australia/Victoria", "Australia/Melbourne"),
    ("Australia/West", "Australia/Perth"),
    ("Australia/Yancowinna", "Australia/Broken_Hill"),
    ("Brazil/Acre", "America/Rio_Branco"),
    ("Brazil/DeNoronha", "America/Noronha"),
    ("Brazil/East", "America/Sao_Paulo"),
    ("Brazil/West", "America/Manaus"),
    ("CET", "Europe/Brussels"),
    ("Canada/Atlantic", "America/Halifax"),
    ("Canada/Central", "America/Winnipeg"),
    ("Canada/Eastern", "America/Toronto"),
    ("Canada/Mountain", "America/Edmonton"),
    ("Canada/Newfoundland", "America/St_Johns"),
    ("Canada/Pacific", "America/Vancouver"),
    ("Canada/Saskatchewan", "America/Regina"),
    ("Canada/Yukon", "America/Whitehorse"),
    ("Chile/Continental", "America/Santiago"),
    ("Chile/EasterIsland", "Pacific/Easter"),
    ("Cuba", "America/Havana"),
    ("EET", "Europe/Athens"),
    ("EST", "America/Panama"),
    ("Egypt", "Africa/Cairo"),
    ("Eire", "Europe/Dublin"),
    ("Etc/GMT", "UTC"),
    ("Etc/GMT+0", "UTC"),
    ("Etc/GMT-0", "UTC"),
    ("Etc/GMT0", "UTC"),
    ("Etc/Greenwich", "UTC"),
    ("Etc/UCT", "UTC"),
    ("Etc/UTC", "UTC"),
    ("Etc/Universal", "UTC"),
    ("Etc/Zulu", "UTC"),
    ("Europe/Belfast", "Europe/London"),
    ("Europe/Kyiv", "Europe/Kiev"),
    ("Europe/Nicosia", "Asia/Nicosia"),
    ("Europe/Tiraspol", "Europe/Chisinau"),
    ("Europe/Uzhgorod", "Europe/Kiev"),
    ("Europe/Zaporozhye", "Europe/Kiev"),
    ("GB", "Europe/London"),
    ("GB-Eire", "Europe/London"),
    ("GMT", "+00:00"),
    ("GMT+0", "UTC"),
    ("GMT-0", "UTC"),
    ("GMT0", "UTC"),
    ("Greenwich", "UTC"),
    ("HST", "Pacific/Honolulu"),
    ("Hongkong", "Asia/Hong_Kong"),
    ("Iceland", "Atlantic/Reykjavik"),
    ("Iran", "Asia/Tehran"),
    ("Israel", "Asia/Jerusalem"),
    ("Jamaica", "America/Jamaica"),
    ("Japan", "Asia/Tokyo"),
    ("Kwajalein", "Pacific/Kwajalein"),
    ("Libya", "Africa/Tripoli"),
    ("MET", "Europe/Brussels"),
    ("MST", "America/Phoenix"),
    ("Mexico/BajaNorte", "America/Tijuana"),
    ("Mexico/BajaSur", "America/Mazatlan"),
    ("Mexico/General", "America/Mexico_City"),
    ("NZ", "Pacific/Auckland"),
    ("NZ-CHAT", "Pacific/Chatham"),
    ("Navajo", "America/Denver"),
    ("PRC", "Asia/Shanghai"),
    ("Pacific/Chuuk", "Pacific/Truk"),
    ("Pacific/Johnston", "Pacific/Honolulu"),
    ("Pacific/Kanton", "Pacific/Enderbury"),
    ("Pacific/Pohnpei", "Pacific/Ponape"),
    ("Pacific/Samoa", "Pacific/Pago_Pago"),
    ("Pacific/Yap", "Pacific/Truk"),
    ("Poland", "Europe/Warsaw"),
    ("Portugal", "Europe/Lisbon"),
    ("ROC", "Asia/Taipei"),
    ("ROK", "Asia/Seoul"),
    ("Singapore", "Asia/Singapore"),
    ("Turkey", "Europe/Istanbul"),
    ("UCT", "UTC"),
    ("US/Alaska", "America/Anchorage"),
    ("US/Aleutian", "America/Adak"),
    ("US/Arizona", "America/Phoenix"),
    ("US/Central", "America/Chicago"),
    ("US/East-Indiana", "America/Indianapolis"),
    ("US/Eastern", "America/New_York"),
    ("US/Hawaii", "Pacific/Honolulu"),
    ("US/Indiana-Starke", "America/Indiana/Knox"),
    ("US/Michigan", "America/Detroit"),
    ("US/Mountain", "America/Denver"),
    ("US/Pacific", "America/Los_Angeles"),
    ("US/Samoa", "Pacific/Pago_Pago"),
    ("Universal", "UTC"),
    ("W-SU", "Europe/Moscow"),
    ("WET", "Europe/Lisbon"),
    ("Zulu", "UTC"),
];

/// The zone a cron job's wall clock is in.
#[derive(Debug, Clone, PartialEq)]
pub struct Zone {
    kind: Kind,
}

#[derive(Debug, Clone, PartialEq)]
enum Kind {
    /// luxon's `FixedOffsetZone`: minutes east of UTC.
    Fixed(f64),
    /// luxon's `IANAZone` with the name it was made from (as written): offsets from the
    /// bundled tz data.
    Iana(TimeZone, String),
    /// luxon's `SystemZone` (the process zone): offsets from the bundled tz data.
    System(TimeZone),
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

/// The bundled zone named exactly `name` (ASCII case-insensitively, as ICU compares),
/// parsed once per process.
fn bundled(name: &str) -> Option<(&'static str, TimeZone)> {
    static PARSED: Mutex<BTreeMap<&'static str, TimeZone>> = Mutex::new(BTreeMap::new());
    let (canonical, data) = jiff_tzdb::get(name)?;
    let mut parsed = PARSED.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(tz) = parsed.get(canonical) {
        return Some((canonical, tz.clone()));
    }
    let tz = TimeZone::tzif(canonical, data).ok()?;
    parsed.insert(canonical, tz.clone());
    Some((canonical, tz))
}

impl Zone {
    /// `FixedOffsetZone.instance(minutes)` (`-0` is the zero offset).
    fn fixed(minutes: f64) -> Zone {
        Zone {
            kind: Kind::Fixed(minutes + 0.0),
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
        Zone::process().map(|(tz, _)| Zone {
            kind: Kind::System(tz),
        })
    }

    /// The zone cron gives a `CronTime` made with neither `timeZone` nor `utcOffset`: the
    /// process zone by the name ICU gives it (`Intl.DateTimeFormat().resolvedOptions()
    /// .timeZone`, `time.js:27-30`), which luxon turns into a zone of its own: `UTC` is
    /// the fixed zero offset, any other name an IANA zone of that name. Refused as
    /// [`Zone::system`] refuses.
    pub fn cron_default() -> Result<Zone, String> {
        let (tz, name) = Zone::process()?;
        let intl = INTL_NAMES
            .binary_search_by_key(&name.as_str(), |(name, _)| name)
            .map_or(name.as_str(), |i| INTL_NAMES[i].1);
        Ok(match intl {
            "UTC" => Zone::fixed(0.0),
            // An offset id: an IANA zone for luxon, whose offset is always zero.
            "+00:00" => Zone {
                kind: Kind::Iana(TimeZone::UTC, intl.to_owned()),
            },
            _ => Zone {
                kind: Kind::Iana(bundled(intl).map_or(tz, |(_, tz)| tz), intl.to_owned()),
            },
        })
    }

    /// The process zone's data and its name as `TZ` or `/etc/localtime` gives it.
    fn process() -> Result<(TimeZone, String), String> {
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
                Ok((tz, name))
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
                kind: Kind::Iana(tz, name.to_owned()),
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
    /// luxon reads it back from `Intl` (`(asUTC - asTS) / 60000`, NaN out of range); the
    /// process zone's is `-new Date(ts).getTimezoneOffset()`, whole minutes (V8 truncates
    /// an offset of local mean time such as +08:27:52 to +08:27).
    pub fn offset_at(&self, ts: f64) -> f64 {
        let exact = |tz: &TimeZone| {
            if !ts.is_finite() {
                return f64::NAN;
            }
            let second = (ts / 1000.0).floor() * 1000.0;
            match Timestamp::from_millisecond(second as i64) {
                Ok(at) => f64::from(tz.to_offset(at).seconds()) / 60.0,
                Err(_) => f64::NAN,
            }
        };
        match &self.kind {
            Kind::Fixed(minutes) => *minutes,
            Kind::Iana(tz, _) => exact(tz),
            Kind::System(tz) => exact(tz).trunc() + 0.0,
        }
    }

    /// luxon's `zone.isUniversal`: a fixed offset, which `toISO()` writes as `Z` when it
    /// is zero.
    pub fn is_universal(&self) -> bool {
        matches!(self.kind, Kind::Fixed(_))
    }

    /// What cron's 8-year error quotes as the `Time Zone` of a start in this zone
    /// (`start.zone.zoneName ?? start.zone.fixed`): an IANA zone's name as written, a
    /// fixed offset's minutes (`String(n)`); `None` for the process zone, which has
    /// neither (cron then writes `""`).
    pub fn label(&self) -> Option<String> {
        match &self.kind {
            Kind::Fixed(minutes) => Some(format!("{minutes}")),
            Kind::Iana(_, name) => Some(name.clone()),
            Kind::System(_) => None,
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
