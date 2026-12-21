import { Controller, Get } from '@nestjs/common';
import { Throttle } from '@nestjs/throttler';

@Throttle({ default: { limit: 2, ttl: 30_000, blockDuration: 10_000 } })
@Controller('class')
export class ClassLimitsController {
  @Get('a')
  a() {
    return 'a';
  }

  // The handler's `limit` wins; `ttl` and `blockDuration` stay the class's.
  @Throttle({ default: { limit: 1 } })
  @Get('b')
  b() {
    return 'b';
  }
}
