import { Injectable, Logger } from '@nestjs/common';
import { Cron, CronExpression } from '@nestjs/schedule';

const sleep = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

/**
 * Every second, a job that runs 1.5 s: without `waitForCompletion` its ticks overlap;
 * with it, a tick that comes while the job runs is skipped. A disabled job never runs.
 */
@Injectable()
export class OverlapService {
  private readonly overlap = new Logger('Overlap');
  private readonly skip = new Logger('Skip');
  private overlapRuns = 0;
  private skipRuns = 0;

  @Cron(CronExpression.EVERY_SECOND, { name: 'overlap' })
  async overlapping() {
    const run = ++this.overlapRuns;
    this.overlap.log(`start ${run}`);
    await sleep(1500);
    this.overlap.log(`end ${run}`);
  }

  @Cron('* * * * * *', { name: 'skip', waitForCompletion: true })
  async skipping() {
    const run = ++this.skipRuns;
    this.skip.log(`start ${run}`);
    await sleep(1300);
    this.skip.log(`end ${run}`);
  }

  @Cron('* * * * * *', { disabled: true })
  never() {
    this.overlap.error('a disabled job ran');
  }
}
