import { Controller, Get } from '@nestjs/common';
import { SchedulerRegistry } from '@nestjs/schedule';
import { CronJob } from 'cron';
import { EnvJobs } from './env-jobs.service';

@Controller('env')
export class EnvController {
  constructor(
    private readonly registry: SchedulerRegistry,
    private readonly jobs: EnvJobs,
  ) {}

  /** The decorator jobs whose expression and zone Node read from the environment. */
  @Get('jobs')
  async read() {
    await new Promise((resolve) => setTimeout(resolve, 1200));
    const names = ['env-report', 'env-empty-zone', 'env-unset', 'env-inline', 'const-object'];
    return {
      next: names.map((name) => this.registry.getCronJob(name).nextDate().toISO()),
      active: names.map((name) => this.registry.getCronJob(name).isActive),
      ticking: this.jobs.ticked() > 0,
      tickingActive: this.registry.getCronJob('env-ticking').isActive,
    };
  }

  /** `fireOnTick()` and `stop()` left alone: Nest's wrapper runs the method at once. */
  @Get('fire')
  fire() {
    const job = this.registry.getCronJob('env-report');
    const before = this.jobs.ranSoFar();
    job.fireOnTick();
    const atOnce = this.jobs.ranSoFar();
    this.registry.getCronJob('env-empty-zone').fireOnTick();
    job.stop();
    return { before, atOnce, after: this.jobs.ranSoFar(), active: job.isActive };
  }

  /** A `waitForCompletion` job: `fireOnTick()` runs to the callback's first await, `stop()` waits for it. */
  @Get('settle')
  async settle() {
    const log: string[] = [];
    const job = new CronJob('0 0 9 1 1 *', async () => {
      log.push('start');
      await new Promise((resolve) => setTimeout(resolve, 150));
      log.push('end');
    }, null, true, 'UTC', null, false, undefined, undefined, true);
    job.fireOnTick();
    const running = job.isCallbackRunning;
    job.stop();
    const stopped = { active: job.isActive, log: [...log] };
    await new Promise((resolve) => setTimeout(resolve, 400));
    return { running, stopped, log, after: job.isCallbackRunning };
  }
}
