// @nestjs/schedule's jobs made at run time and cron's own objects (M17b): `new CronJob()`,
// `CronJob.from()`, `new CronTime()`, `SchedulerRegistry.addCronJob()`/`addInterval()`/
// `addTimeout()` with their get and delete calls, and the luxon `DateTime`s of
// `nextDate()`, and `@Cron()` jobs whose expression and zone are module-level values read
// from the environment (./settings.ts). Routes answer deterministic summaries (flags, counts with thresholds,
// dates of fixed instants or of next January 1st); difftest/schedule.mjs compares cron's
// `[Cron] error in callback` lines (DYNAMIC_MODE=errors) and what is left at shutdown
// (DYNAMIC_MODE=shutdown).
import { NestFactory } from '@nestjs/core';
import { AppModule } from './app.module';

async function bootstrap() {
  const app = await NestFactory.create(AppModule);
  app.enableShutdownHooks();
  await app.listen(process.env.PORT ?? 3000);
}
void bootstrap();
