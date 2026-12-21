import { Injectable } from '@nestjs/common';
import { Cron, CronExpression, Interval, Timeout } from '@nestjs/schedule';

const sleep = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));
const SECOND = 1000;
const NAMES = { late: 'late' };

@Injectable()
export class JobsService {
  readonly fired: string[] = [];
  fast = 0;
  slow = 0;
  ticks = 0;
  zoned = 0;
  offset = 0;
  disabled = 0;

  /** What the jobs did so far. */
  state() {
    return { fired: this.fired, fast: this.fast, slow: this.slow, ticks: this.ticks, zoned: this.zoned, offset: this.offset, disabled: this.disabled };
  }

  // 100 ms apart, so a loaded machine keeps them in order (`mid` pushes after a 1 ms
  // sleep of its own, which must still come before `late`).
  @Timeout(NAMES.late, 600)
  late() {
    this.fired.push('late');
  }

  @Timeout(100)
  early() {
    this.fired.push('early');
  }

  @Timeout('mid', 2 * 200)
  async mid() {
    await sleep(1);
    this.fired.push('mid');
  }

  @Timeout('', 300)
  blank() {
    this.fired.push('blank');
  }

  @Interval('fast', 30)
  onFast() {
    this.fast += 1;
  }

  @Interval(45)
  onSlow() {
    this.slow += 1;
  }

  @Cron(CronExpression.EVERY_SECOND, { name: 'tick' })
  onTick(onComplete?: unknown) {
    this.ticks += onComplete === undefined ? 1 : 100;
  }

  @Cron('* * * * * *', { name: 'zoned', timeZone: 'Asia/Seoul' })
  onZoned() {
    this.zoned += 1;
  }

  @Cron(`*/1 * * * * *`, { name: 'offset', utcOffset: 9 * 60 })
  onOffset() {
    this.offset += 1;
  }

  @Cron('* * * * * *', { name: 'off', disabled: true })
  onOff() {
    this.disabled += 1;
  }

  @Cron('* * * * * *', { name: '' })
  unnamed() {}

  @Cron('0 0 1 1 *', { name: 'yearly', threshold: SECOND })
  yearly() {}
}
