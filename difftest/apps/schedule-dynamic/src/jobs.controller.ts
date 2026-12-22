import { Controller, Get } from '@nestjs/common';
import { SchedulerRegistry } from '@nestjs/schedule';
import { CronJob, CronTime } from 'cron';

const NEXT_NEW_YEAR = '0 0 9 1 1 *';

@Controller('jobs')
export class JobsController {
  private ticks = 0;
  private intervalTicks = 0;
  private timeoutFired = false;
  private initTicks = 0;
  private fired = 0;

  constructor(private readonly registry: SchedulerRegistry) {}

  /** A job ticking every second, added to the registry. */
  @Get('make')
  make() {
    const job = new CronJob('* * * * * *', () => {
      this.ticks += 1;
    }, null, true);
    this.registry.addCronJob('a', job);
    const next = job.nextDate();
    return {
      isActive: job.isActive,
      isCallbackRunning: job.isCallbackRunning,
      near: next.toMillis() - Date.now() <= 1000,
      whole: next.toMillis() % 1000,
      lastDate: job.lastDate(),
      exists: this.registry.doesExist('cron', 'a'),
      same: this.registry.getCronJob('a') === job,
      names: Array.from(this.registry.getCronJobs().keys()),
    };
  }

  /** A second job under the same name: Nest's registry throws. */
  @Get('dup')
  dup() {
    this.registry.addCronJob('a', new CronJob('* * * * * *', () => {}));
    return 'not reached';
  }

  @Get('wait')
  async wait() {
    await new Promise((resolve) => setTimeout(resolve, 2300));
    const job = this.registry.getCronJob('a');
    return { ticked: this.ticks >= 2, last: job.lastDate() !== null, active: job.isActive };
  }

  /** `nextDate()` in zones, offsets and the process's zone (TZ=UTC), and its conversions. */
  @Get('zones')
  zones() {
    const zones = ['Asia/Seoul', 'UTC', 'Etc/UTC', 'America/New_York', 'Europe/London', 'Asia/Kolkata', ''];
    const named = zones.map((zone) => CronJob.from({ cronTime: NEXT_NEW_YEAR, onTick: () => {}, timeZone: zone }).nextDate().toISO());
    const offsets = [540, 0, -90].map((minutes) => CronJob.from({ cronTime: NEXT_NEW_YEAR, onTick: () => {}, utcOffset: minutes }).nextDate().toISO());
    const plain = new CronJob(NEXT_NEW_YEAR, () => {});
    const dt = plain.nextDate();
    return {
      named,
      offsets,
      iso: dt.toISO(),
      json: dt.toJSON(),
      str: dt.toString(),
      template: `next ${dt}`,
      concatenated: '' + dt,
      text: String(dt),
      millis: dt.toMillis(),
      valueOf: dt.valueOf(),
      jsDate: dt.toJSDate().toISOString(),
      later: dt.toMillis() > Date.now(),
      body: dt,
    };
  }

  @Get('next-dates')
  nextDates() {
    const job = new CronJob('0 0 12 1 1 *', () => {}, null, false, 'Asia/Seoul');
    return {
      three: job.nextDates(3).map((d) => d.toISO()),
      none: job.nextDates().length,
      zero: job.nextDates(0).length,
      active: job.isActive,
    };
  }

  /** `CronTime`: fixed starts around DST changes (cron 4.4.0, 4.4.1 and 4.4.2 differ here). */
  @Get('times')
  times() {
    const ny = new CronTime('0 0 2 * * *', 'America/New_York');
    const sydney = new CronTime('0 30 2 * * *', 'Australia/Sydney');
    return {
      nyFall: ny.getNextDateFrom(new Date('2026-10-31T06:00:00Z'), 'America/New_York').toISO(),
      nyFallUtc: ny.getNextDateFrom(new Date('2026-10-31T06:00:00Z')).toISO(),
      nySpring: ny.getNextDateFrom(new Date('2026-03-07T12:00:00Z'), 'America/New_York').toISO(),
      sydneySpring: sydney.getNextDateFrom(new Date('2026-10-02T18:00:00Z'), 'Australia/Sydney').toISO(),
      sydneyFall: sydney.getNextDateFrom(new Date('2026-04-04T12:00:00Z'), 'Australia/Sydney').toISO(),
      halfHour: new CronTime('0 30 1 * * *', 'America/New_York').getNextDateFrom(new Date('2026-11-01T05:10:00Z'), 'America/New_York').toISO(),
      sendAt: new CronTime(NEXT_NEW_YEAR).sendAt().toISO(),
      two: new CronTime(NEXT_NEW_YEAR, 'Asia/Seoul').sendAt(2).map((d) => d.toISO()),
      timeout: new CronTime(NEXT_NEW_YEAR).getTimeout() > 0,
    };
  }

  /** cron's errors: their messages as cron writes them. */
  @Get('errors')
  async errors() {
    const messages: string[] = [];
    // Both a time zone and a UTC offset (the types forbid it; JavaScript callers can).
    const offset: any = 60;
    try {
      new CronTime('61 * * * * *');
    } catch (e) {
      messages.push((e as Error).message);
    }
    try {
      new CronTime('* * * * *', 'Mars/Phobos');
    } catch (e) {
      messages.push((e as Error).message);
    }
    try {
      new CronTime('* * * * *', 'UTC', offset);
    } catch (e) {
      messages.push((e as Error).message);
    }
    try {
      CronJob.from({ cronTime: '* * * * *', onTick: () => {}, timeZone: 'UTC', utcOffset: offset });
    } catch (e) {
      messages.push((e as Error).message);
    }
    try {
      new CronTime('0 0 30 2 *').sendAt();
    } catch (e) {
      messages.push((e as Error).message.split('\n')[0]);
    }
    const job = new CronJob(NEXT_NEW_YEAR, () => {});
    try {
      job.setTime('* * * * *' as unknown as CronTime);
    } catch (e) {
      messages.push(`${(e as Error).name}: ${(e as Error).message}`);
    }
    return messages;
  }

  /** A cron error that escapes the route: Nest answers 500. */
  @Get('throws')
  throws() {
    return new CronJob('* * * * * * * *', () => {}).isActive;
  }

  @Get('set-time')
  async setTime() {
    const job = new CronJob('0 0 0 1 1 *', () => {}, null, true, 'UTC');
    job.setTime(new CronTime('0 0 12 1 1 *', 'Asia/Seoul'));
    const first = { active: job.isActive, next: job.nextDate().toISO() };
    await job.stop();
    job.setTime(new CronTime('0 0 6 1 1 *'));
    return { first, active: job.isActive, next: job.nextDate().toISO() };
  }

  @Get('run-on-init')
  async runOnInit() {
    const job = new CronJob(NEXT_NEW_YEAR, () => {
      this.initTicks += 1;
    }, null, false, 'UTC', null, true);
    const atOnce = this.initTicks;
    await job.fireOnTick();
    return { atOnce, after: this.initTicks, last: job.lastDate() !== null, active: job.isActive };
  }

  /** `waitForCompletion`: a second tick while one runs is skipped. */
  @Get('wait-for-completion')
  async waitForCompletion() {
    const job = CronJob.from({
      cronTime: NEXT_NEW_YEAR,
      onTick: async () => {
        this.fired += 1;
        await new Promise((resolve) => setTimeout(resolve, 200));
      },
      waitForCompletion: true,
    });
    await Promise.all([job.fireOnTick(), job.fireOnTick()]);
    return { fired: this.fired, after: job.isCallbackRunning };
  }

  @Get('interval')
  async interval() {
    const iv = setInterval(() => {
      this.intervalTicks += 1;
    }, 100);
    this.registry.addInterval('i', iv);
    const t = setTimeout(() => {
      this.timeoutFired = true;
    }, 50);
    this.registry.addTimeout('t', t);
    await new Promise((resolve) => setTimeout(resolve, 380));
    return {
      intervals: this.registry.getIntervals(),
      timeouts: this.registry.getTimeouts(),
      same: this.registry.getInterval('i') === iv,
      sameTimeout: this.registry.getTimeout('t') === t,
      ticks: this.intervalTicks >= 2,
      fired: this.timeoutFired,
      exists: this.registry.doesExist('interval', 'i'),
    };
  }

  @Get('interval-dup')
  intervalDup() {
    this.registry.addTimeout('t', setTimeout(() => {}, 10));
    return 'not reached';
  }

  @Get('missing')
  missing() {
    return this.registry.getInterval('nope');
  }

  @Get('delete')
  async remove() {
    this.registry.deleteCronJob('a');
    this.registry.deleteInterval('i');
    this.registry.deleteTimeout('t');
    const ticks = this.ticks;
    const intervalTicks = this.intervalTicks;
    await new Promise((resolve) => setTimeout(resolve, 1300));
    return {
      cronFrozen: this.ticks === ticks,
      intervalFrozen: this.intervalTicks === intervalTicks,
      exists: [this.registry.doesExist('cron', 'a'), this.registry.doesExist('interval', 'i'), this.registry.doesExist('timeout', 't')],
      size: this.registry.getCronJobs().size,
    };
  }
}
