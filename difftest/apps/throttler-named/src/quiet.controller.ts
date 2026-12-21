import { Controller, Get } from '@nestjs/common';
import { SkipThrottle } from '@nestjs/throttler';

// Only `quiet` (setHeaders: false) counts: no headers, also not on the 429.
@SkipThrottle({ long: true, short: true })
@Controller('quiet')
export class QuietController {
  @Get()
  get() {
    return 'quiet';
  }
}
