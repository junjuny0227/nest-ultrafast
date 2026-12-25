import { Controller, ParseIntPipe, Post, Query } from '@nestjs/common';
import { AuditsService } from './audits.service.js';

@Controller('audits')
export class AuditsController {
  constructor(private readonly audits: AuditsService) {}

  @Post('in-transaction')
  inTransaction(@Query('n', ParseIntPipe) n: number) {
    return this.audits.inTransaction(n);
  }

  @Post('on-pool')
  onPool(@Query('n', ParseIntPipe) n: number) {
    return this.audits.onPool(n);
  }

  @Post('transactions')
  transactions(@Query('n', ParseIntPipe) n: number) {
    return this.audits.transactions(n);
  }
}
