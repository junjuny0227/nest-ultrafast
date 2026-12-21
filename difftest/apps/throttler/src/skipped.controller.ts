import { Controller, Get } from '@nestjs/common';
import { SkipThrottle, Throttle } from '@nestjs/throttler';

@SkipThrottle()
@Controller('skipped')
export class SkippedController {
  @Get()
  all() {
    return 'skipped';
  }

  // Back in: the handler's `false` overrides the class's `true`.
  @SkipThrottle({ default: false })
  @Throttle({ default: { limit: 1, ttl: 60_000 } })
  @Get('again')
  again() {
    return 'again';
  }
}
