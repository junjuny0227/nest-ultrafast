import { Controller, Get } from '@nestjs/common';
import { SkipThrottle } from '@nestjs/throttler';

// Only `long` counts: the 429 keeps no `short` headers and names `Retry-After-long`.
@SkipThrottle({ short: true, quiet: true })
@Controller('long-only')
export class LongOnlyController {
  @Get()
  get() {
    return { only: 'long' };
  }

  @Get('ip')
  ip() {
    return 'ip';
  }
}
