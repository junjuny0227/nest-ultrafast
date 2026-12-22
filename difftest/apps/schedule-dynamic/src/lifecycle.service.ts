import { HttpException, Injectable, Logger, OnApplicationShutdown, OnModuleInit } from '@nestjs/common';
import { SchedulerRegistry } from '@nestjs/schedule';
import { CronJob } from 'cron';

/**
 * DYNAMIC_MODE=errors: jobs whose `onTick` throws (cron prints `[Cron] error in callback`
 * itself, never Nest's logger). DYNAMIC_MODE=shutdown: what is left of run-time jobs,
 * intervals and timeouts when `onApplicationShutdown` runs.
 */
@Injectable()
export class LifecycleService implements OnModuleInit, OnApplicationShutdown {
  private readonly logger = new Logger('Lifecycle');
  private readonly kept = new Logger('Kept');
  private readonly loose = new Logger('Loose');
  private readonly held: CronJob[] = [];
  private ticks = 0;

  constructor(private readonly registry: SchedulerRegistry) {}

  onModuleInit() {
    const mode = process.env.DYNAMIC_MODE;
    if (mode === 'errors') {
      // Even seconds, odd seconds: what two jobs write never falls in one instant.
      const sync = new CronJob('*/2 * * * * *', () => {
        this.ticks += 1;
        this.logger.log(`sync tick ${this.ticks}`);
        throw new Error('boom sync');
      }, null, true);
      this.registry.addCronJob('sync', sync);
      this.held.push(
        new CronJob('1-59/2 * * * * *', async () => {
          await Promise.resolve();
          throw new HttpException({ reason: 'async' }, 418);
        }, null, true),
      );
      this.held.push(
        CronJob.from({
          cronTime: '1-59/2 * * * * *',
          onTick: async () => {
            this.logger.log('waiting tick');
            await new Promise((resolve) => setTimeout(resolve, 50));
            throw new Error('boom after the wait');
          },
          start: true,
          waitForCompletion: true,
        }),
      );
    }
    if (mode === 'shutdown') {
      const kept = new CronJob('* * * * * *', () => this.kept.log('tick'), null, true);
      this.registry.addCronJob('kept', kept);
      this.held.push(kept);
      this.held.push(new CronJob('* * * * * *', () => this.loose.log('tick'), null, true));
      this.registry.addInterval('every-300', setInterval(() => {
        this.ticks += 1;
      }, 300));
      this.registry.addTimeout('later', setTimeout(() => this.logger.log('never'), 60000));
    }
  }

  onApplicationShutdown(signal?: string) {
    if (process.env.DYNAMIC_MODE !== 'shutdown') return;
    this.logger.log(`shutdown ${signal} crons=${Array.from(this.registry.getCronJobs().keys()).join(',')} intervals=${this.registry.getIntervals().join(',')} timeouts=${this.registry.getTimeouts().join(',')}`);
    this.logger.log(`kept active=${this.held[0].isActive} loose active=${this.held[1].isActive}`);
  }
}
