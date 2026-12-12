import { Controller, Get } from '@nestjs/common';
import { Public } from '../common/metadata';
import { TraceService } from './trace.service';

@Controller('trace')
export class TraceController {
  constructor(private readonly trace: TraceService) {}

  @Get()
  @Public()
  take() {
    return this.trace.take();
  }
}
