import { Injectable, Logger, OnApplicationShutdown } from '@nestjs/common';
import { Cron, Interval, Timeout } from '@nestjs/schedule';

const sleep = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

@Injectable()
export class JobsService implements OnApplicationShutdown {
  private readonly logger = new Logger('Jobs');
  private runs = 0;

  @Timeout(50)
  started() {
    this.logger.log('the timeout ran');
  }

  /** `intervals: false`: never mounted. */
  @Interval(100)
  interval() {
    this.logger.error('an interval ran');
  }

  @Cron('* * * * * *', { name: 'waiting', waitForCompletion: true })
  async waiting() {
    const run = ++this.runs;
    this.logger.log(`start ${run}`);
    await sleep(600);
    this.logger.log(`end ${run}`);
  }

  onApplicationShutdown(signal?: string) {
    this.logger.log(`shutdown ${signal}`);
  }
}
