import { Controller, Get } from '@nestjs/common';
import { SchedulerRegistry, Timeout as ScheduleTimeout } from '@nestjs/schedule';
import { JobsService } from './jobs.service';

const sleep = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));
/** A random UUID (an unnamed job) as `<uuid>`. */
const shown = (name: string) => (name.length === 36 ? '<uuid>' : name);

@Controller()
export class JobsController {
  ctl = false;

  constructor(
    private readonly registry: SchedulerRegistry,
    private readonly jobs: JobsService,
  ) {}

  @ScheduleTimeout('ctl', 200)
  onController() {
    this.ctl = true;
  }

  @Get('timeouts')
  async timeouts() {
    await sleep(1000);
    return { fired: this.jobs.state().fired, ctl: this.ctl };
  }

  @Get('registry')
  registryNames() {
    return {
      timeouts: this.registry.getTimeouts().map(shown),
      intervals: this.registry.getIntervals().map(shown),
      cron: Array.from(this.registry.getCronJobs().keys()).map(shown),
      size: this.registry.getCronJobs().size,
    };
  }

  @Get('exists')
  exists() {
    return [
      this.registry.doesExist('cron', 'tick'),
      this.registry.doesExist('cron', 'nope'),
      this.registry.doesExist('interval', 'fast'),
      this.registry.doesExist('timeout', 'late'),
      this.registry.doesExist('timeout', ''),
      this.registry.doesExist('interval', 'tick'),
    ];
  }

  @Get('counts')
  async counts() {
    await sleep(1100);
    const jobs = this.jobs.state();
    return {
      fast: jobs.fast >= 10,
      slow: jobs.slow >= 5,
      ticks: jobs.ticks >= 1 && jobs.ticks < 100,
      zoned: jobs.zoned >= 1,
      offset: jobs.offset >= 1,
      disabled: jobs.disabled,
    };
  }

  @Get('stop-tick')
  async stopTick() {
    const job = this.registry.getCronJob('tick');
    await job.stop();
    const before = this.jobs.state().ticks;
    await sleep(1100);
    return { same: this.jobs.state().ticks === before, last: job.lastDate() !== null };
  }

  @Get('start-tick')
  async startTick() {
    this.registry.getCronJob('tick').start();
    const before = this.jobs.state().ticks;
    await sleep(1100);
    return { more: this.jobs.state().ticks > before };
  }

  @Get('off')
  off() {
    const job = this.registry.getCronJob('off');
    return { last: job.lastDate(), same: job === this.registry.getCronJobs().get('off') };
  }

  @Get('delete-fast')
  async deleteFast() {
    this.registry.deleteInterval('fast');
    const at = this.jobs.state().fast;
    await sleep(100);
    return { same: this.jobs.state().fast === at, intervals: this.registry.getIntervals().map(shown) };
  }

  @Get('delete-late')
  deleteLate() {
    this.registry.deleteTimeout('late');
    return this.registry.getTimeouts().map(shown);
  }

  @Get('delete-zoned')
  deleteZoned() {
    this.registry.deleteCronJob('zoned');
    return { exists: this.registry.doesExist('cron', 'zoned'), size: this.registry.getCronJobs().size };
  }

  @Get('missing-cron')
  missingCron() {
    return this.registry.getCronJob('nope');
  }

  @Get('missing-empty')
  missingEmpty() {
    return this.registry.getCronJob('');
  }

  @Get('missing-interval')
  missingInterval() {
    this.registry.deleteInterval('zoned');
  }

  @Get('missing-timeout')
  missingTimeout() {
    this.registry.deleteTimeout('fast');
  }

  @Get('delete-twice')
  deleteTwice() {
    this.registry.deleteCronJob('yearly');
    this.registry.deleteCronJob('yearly');
  }
}
