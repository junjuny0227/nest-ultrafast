import { Injectable, Logger } from '@nestjs/common';

// Module-level code that runs while this file loads, before `bootstrap()` is called:
// with LOAD_FAIL set it throws, which Node reports as an uncaught exception (status 1;
// no `.catch()` handler is attached yet).
function checked(value: string | undefined): string {
  if (value) {
    throw new Error(`loading failed: ${value}`);
  }
  return 'loaded';
}

const LOADED = checked(process.env.LOAD_FAIL);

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
    return `zone ${name} (${LOADED})`;
  }
}
