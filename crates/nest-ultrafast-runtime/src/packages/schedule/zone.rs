//! The zones of cron jobs: offsets of a named zone at an instant, and luxon 3.7's
//! resolution of a local wall time to an instant (`objToTS`/`fixOffset`), the parts cron
//! 4.4.0 uses.
//!
//! Not ported yet (M17 b1): every constructor refuses, so no [`Zone`] exists.

/// The zone a cron job's wall clock is in.
#[derive(Debug, Clone, PartialEq)]
pub struct Zone {
    /// None yet: the constructors make no value until the port lands.
    pending: std::convert::Infallible,
}

/// Why a zone cannot be made yet.
fn not_ported() -> String {
    "nest-ultrafast does not reproduce the time zones of @nestjs/schedule yet".to_owned()
}

impl Zone {
    /// The process's zone, as Node's ICU reads it (`TZ`, else the system's):
    /// `Intl.DateTimeFormat().resolvedOptions().timeZone`.
    pub fn system() -> Result<Zone, String> {
        Err(not_ported())
    }

    /// A `timeZone` option, as written: the zone, or the message of the error cron
    /// throws for it.
    pub fn named(name: &str) -> Result<Zone, String> {
        let _ = name;
        Err(not_ported())
    }

    /// A `utcOffset` option in minutes (luxon's `UTC+hh:mm` zone): the zone, or the
    /// message of the error cron throws for it.
    pub fn utc_offset(minutes: f64) -> Result<Zone, String> {
        let _ = minutes;
        Err(not_ported())
    }

    /// Anything, from a zone, which cannot exist yet.
    pub(super) fn unreachable<T>(self) -> T {
        match self.pending {}
    }
}
