import { Controller, Get } from '@nestjs/common';
import { CronJob, CronTime } from 'cron';

@Controller('cron')
export class CronController {
  private ticks = 0;
  private readonly jobs: CronJob[] = [];

  /** Fixed starts around DST changes: 4.4.1 and 4.4.2 answer differently from 4.4.0. */
  @Get('times')
  times() {
    const ny = new CronTime('0 0 2 * * *', 'America/New_York');
    const sydney = new CronTime('0 30 2 * * *', 'Australia/Sydney');
    return {
      nyFall: ny.getNextDateFrom(new Date('2026-10-31T06:00:00Z'), 'America/New_York').toISO(),
      nySpring: ny.getNextDateFrom(new Date('2026-03-07T12:00:00Z'), 'America/New_York').toISO(),
      sydneySpring: sydney.getNextDateFrom(new Date('2026-10-02T18:00:00Z'), 'Australia/Sydney').toISO(),
      sydneyFall: sydney.getNextDateFrom(new Date('2026-04-04T12:00:00Z'), 'Australia/Sydney').toISO(),
      halfHour: new CronTime('0 30 1 * * *', 'America/New_York').getNextDateFrom(new Date('2026-11-01T05:10:00Z'), 'America/New_York').toISO(),
      daily: ['Australia/Sydney', 'America/Sao_Paulo', 'Pacific/Auckland', 'Europe/Berlin'].map((zone) =>
        new CronTime('0 0 * * * *', zone).getNextDateFrom(new Date('2026-10-03T15:30:00Z'), zone).toISO(),
      ),
    };
  }

  /** A job ticking every second, held (not in any registry), stopped by a later request. */
  @Get('start')
  start() {
    const job = CronJob.from({
      cronTime: '* * * * * *',
      onTick: () => {
        this.ticks += 1;
      },
      start: true,
      timeZone: 'Asia/Seoul',
    });
    this.jobs.push(job);
    const next = job.nextDate();
    return { active: job.isActive, whole: next.toMillis() % 1000, near: next.toMillis() - Date.now() <= 1000, seoul: next.toISO()!.endsWith('+09:00') };
  }

  @Get('stop')
  async stop() {
    await new Promise((resolve) => setTimeout(resolve, 2300));
    const ticked = this.ticks >= 2;
    await this.jobs[0].stop();
    const ticks = this.ticks;
    await new Promise((resolve) => setTimeout(resolve, 1200));
    return { ticked, active: this.jobs[0].isActive, frozen: this.ticks === ticks, last: this.jobs[0].lastDate() !== null };
  }
}
