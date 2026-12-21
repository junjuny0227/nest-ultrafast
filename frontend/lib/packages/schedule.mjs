// @nestjs/schedule (M17): `ScheduleModule.forRoot()`, `@Cron()`, `@Interval()` and
// `@Timeout()` jobs, and `SchedulerRegistry` calls on the jobs the decorators declare.
//
// Not supported yet: this module is in `PENDING_PACKAGES` (./index.mjs), not in
// `PACKAGES`, so the build still refuses every form of the package with the core's
// diagnostics ("dynamic modules of packages are not supported yet", "`@Cron` is not
// supported yet"). The readers land with the schedule layer (M17 b3), which moves the
// package into `PACKAGES`. The runtime half is
// crates/nest-ultrafast-runtime/src/packages/schedule (cron 4.4.0's `CronTime` and
// luxon's zone resolution in cron.rs and zone.rs).
//
// Versions (M17 scope 1.3): every 12.x release pins cron exactly at 4.4.0, and cron 4.4.0
// floats luxon under `~3.7.0` (3.7.0 to 3.7.2 differ only in luxon's `VERSION` string).
// The forms that answer differently below a 12.0.x release are refused there
// (../versions.mjs `FIXED_IN.scheduleInitialDelay`, `scheduleWaitForCompletion`,
// `scheduleAliasedJobs`). The dynamic API (`new CronJob()`, `CronJob.from()`,
// `addCronJob()`, `addInterval()`, `addTimeout()`, `nextDate()`, applications importing
// `cron` themselves) stays refused in M17.

export default {
  specifier: '@nestjs/schedule',
  versions: ['>=12.0.0 <13.0.0'],
  runtime: [
    ['cron', '4.4.0', '@nestjs/schedule'],
    ['luxon', '>=3.7.0 <4.0.0', 'cron'],
  ],
  help: 'nest-ultrafast does not support @nestjs/schedule yet',
  modules: {},
};
