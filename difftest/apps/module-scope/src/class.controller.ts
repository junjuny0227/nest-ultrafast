import { Controller, Get, Param } from '@nestjs/common';
import { CounterService } from './counter.service';
import { note } from './order';
import { ReportService } from './report.service';

@Controller('class')
export class ClassController {
  constructor(
    private readonly report: ReportService,
    private readonly counter: CounterService,
  ) {
    note('ClassController constructor');
  }

  @Get('report')
  getReport() {
    return this.report.report();
  }

  @Get('add/:item')
  add(@Param('item') item: string) {
    return { summary: this.counter.add(item) };
  }

  @Get('static')
  statics() {
    return { created: CounterService.created, limit: CounterService.LIMIT, loaded: CounterService.LOADED, described: CounterService.describe() };
  }

  @Get('static-bump')
  bump() {
    CounterService.created += 5;
    const before = CounterService.created++;
    return { before, after: CounterService.created, made: CounterService.make('y', 'z') };
  }
}
