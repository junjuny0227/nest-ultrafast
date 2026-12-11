import { Controller, Get, HttpCode, Post, Query } from '@nestjs/common';
import { StatsService } from './stats.service';

@Controller('stats')
export class StatsController {
  constructor(private readonly stats: StatsService) {}

  @Get()
  summary() {
    return this.stats.summary();
  }

  @Post('hit')
  @HttpCode(200)
  hit() {
    return this.stats.hit();
  }

  @Get('logs')
  logs() {
    return this.stats.logs();
  }

  @Get('math')
  math(@Query('a') a: string, @Query('b') b: string) {
    return this.stats.math(Number(a), Number(b));
  }
}
