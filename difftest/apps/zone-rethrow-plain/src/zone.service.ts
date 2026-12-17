import { Injectable, Logger } from '@nestjs/common';

// A provider whose constructor writes a `Logger` line (kept by `bufferLogs`) and then
// may throw inside `NestFactory.create()`.
@Injectable()
export class ZoneService {
  private readonly logger = new Logger(ZoneService.name);

  constructor() {
    this.logger.log('constructing');
    if (process.env.FAIL_CREATE === 'constructor') {
      throw new Error('the zone service failed');
    }
  }

  greet(name: string): string {
    return `zone ${name}`;
  }
}
