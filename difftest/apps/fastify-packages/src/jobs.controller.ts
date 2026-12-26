import { Body, Controller, Delete, Get, Param, Post, Query } from '@nestjs/common';
import { Cron, Interval, SchedulerRegistry } from '@nestjs/schedule';
import { CronJob } from 'cron';

@Controller('jobs')
export class JobsController {
  private ticks = 0;
  private intervals = 0;

  constructor(private readonly registry: SchedulerRegistry) {}

  @Cron('* * * * * *', { name: 'second' })
  tick() {
    this.ticks += 1;
  }

  @Interval('often', 50)
  often() {
    this.intervals += 1;
  }

  @Get()
  list() {
    return { cron: [...this.registry.getCronJobs().keys()], intervals: this.registry.getIntervals() };
  }

  @Get('ticked')
  async ticked() {
    await new Promise((resolve) => setTimeout(resolve, 1200));
    return { ticked: this.ticks > 0, intervals: this.intervals > 1 };
  }

  /** The expression comes from the body, the zone from the query string. */
  @Post(':name')
  add(@Param('name') name: string, @Body('cron') cron: string, @Query('zone') zone?: string) {
    const job = new CronJob(cron, () => {}, null, false, zone);
    this.registry.addCronJob(name, job);
    return { name, active: job.isActive, next: job.nextDate().toISO() };
  }

  @Delete(':name')
  remove(@Param('name') name: string) {
    this.registry.deleteCronJob(name);
  }
}
