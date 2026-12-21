//! `@nestjs/schedule` 12.x (M17): not supported yet.
//!
//! What lands here (M17 scope, section 6.1): [`cron`] (cron 4.4.0's `CronTime`: the
//! parser and the next fire instant) and [`zone`] (the part of luxon's zone arithmetic
//! cron uses), then the explorer and orchestrator hooks, the `SchedulerRegistry`, and
//! cron's `CronJob` start/stop/fireOnTick. Until then nothing calls into this module: the
//! build refuses every form of the package, and the stubs below refuse too.

pub mod cron;
pub mod zone;
