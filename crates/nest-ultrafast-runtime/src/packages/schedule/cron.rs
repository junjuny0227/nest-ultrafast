//! cron 4.4.0's `CronTime` (`dist/time.js`): the parser of a cron expression and the
//! search for its next fire instant (`getNextDateFrom`, through `sendAt`).
//!
//! Not ported yet (M17 b1): [`CronTime`] cannot be made, so nothing computes a fire time.

use super::zone::Zone;

/// A parsed cron expression in its zone.
#[derive(Debug, Clone, PartialEq)]
pub struct CronTime {
    /// None yet: [`CronTime::parse`] makes no value until the port lands.
    pending: std::convert::Infallible,
}

impl CronTime {
    /// `new CronTime(source, ...)` of a cron expression in `zone`: the parsed expression,
    /// or the message of the `CronError` cron 4.4.0 throws, exactly.
    pub fn parse(source: &str, zone: Zone) -> Result<CronTime, String> {
        let _ = source;
        zone.unreachable()
    }

    /// The next fire instant after `instant_ms` (epoch milliseconds), as cron's
    /// `sendAt()`/`getNextDateFrom()` finds it: epoch milliseconds.
    pub fn next_after(&self, instant_ms: f64) -> f64 {
        let _ = instant_ms;
        match self.pending {}
    }
}
