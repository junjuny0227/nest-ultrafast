//! `@nestjs/schedule` 12.x (M17): not supported yet.
//!
//! What lands here (M17 scope, section 6.1): [`cron`] (cron 4.4.0's `CronTime`: the
//! parser and the next fire instant) and [`zone`] (the part of luxon's zone arithmetic
//! cron uses, over the IANA time zone database jiff-tzdb bundles), then the explorer and
//! orchestrator hooks, the `SchedulerRegistry`, and cron's `CronJob` start/stop/fireOnTick.
//! Until then nothing calls into this module: the build refuses every form of the package.
//!
//! Both modules sit behind the runtime's cargo feature `schedule` (the tz data is about
//! 0.5 MB), which the prebuilt engine always has.

#[cfg(feature = "schedule")]
pub mod cron;
#[cfg(feature = "schedule")]
pub mod zone;
