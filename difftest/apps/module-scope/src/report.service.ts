import { Injectable } from '@nestjs/common';
import { CounterService } from './counter.service';
import { ORDER, note } from './order';
import { ScopeService } from './scope.service';

@Injectable()
export class ReportService {
  private readonly initial: string;
  private readonly field = note('ReportService field');
  private levels: object;

  constructor(
    counter: CounterService,
    private readonly scope: ScopeService,
  ) {
    note('ReportService constructor');
    this.initial = counter.add('from constructor');
    this.levels = this.scope.levels();
    if (CounterService.created > 0) {
      note(`ReportService sees ${CounterService.describe()}`);
    }
  }

  report() {
    return { initial: this.initial, field: this.field, levels: this.levels, order: ORDER, made: CounterService.make('x') };
  }
}
