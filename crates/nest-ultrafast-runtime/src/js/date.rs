//! `Date` where Express and its packages use it on the wire: `toUTCString()` of a
//! file's modification time (`Last-Modified`), and `Date.parse()` of the request's
//! `If-Modified-Since`, `If-Unmodified-Since` and `If-Range` dates.
//!
//! V8's `Date.parse` accepts far more than HTTP dates (its legacy parser reads almost
//! anything with numbers in it, some of it in the local time zone). This reads the
//! forms clients send (RFC 9110's IMF-fixdate, which is what `Last-Modified` holds,
//! and ISO 8601 in UTC) and gives up on the rest ([`DateParse::Unsupported`]), so the
//! caller can refuse the request instead of guessing.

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

/// `Date.parse(text)` for HTTP dates; see the module documentation.
pub fn parse(text: &str) -> DateParse {
    if let Some(time) = parse_imf(text).or_else(|| parse_iso(text)) {
        return DateParse::Time(time);
    }
    if text.bytes().any(|b| b.is_ascii_digit()) {
        DateParse::Unsupported
    } else {
        DateParse::Invalid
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

/// `1994-11-06`, `1994-11-06T08:49Z`, `1994-11-06T08:49:37.250Z`.
fn parse_iso(text: &str) -> Option<f64> {
    let (date, time) = match text.split_once('T') {
        Some((date, time)) => (date, Some(time.strip_suffix('Z')?)),
        None => (text, None),
    };
    let mut parts = date.split('-');
    let year = digits(parts.next()?, 4, 4)?;
    let month = digits(parts.next()?, 2, 2)?;
    let day = digits(parts.next()?, 2, 2)?;
    if parts.next().is_some() {
        return None;
    }
    let (hour, minute, second, millis) = match time {
        None => (0, 0, 0, 0),
        Some(time) => {
            let (clock_part, millis) = match time.split_once('.') {
                Some((clock_part, fraction)) => (clock_part, digits(fraction, 3, 3)?),
                None => (time, 0),
            };
            let (hour, minute, second) = clock(clock_part)?;
            (hour, minute, second, millis)
        }
    };
    time_value(i64::from(year), month, day, hour, minute, second, millis)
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
