import { Controller, Get, UseGuards } from '@nestjs/common';
import { SkipThrottle, Throttle, ThrottlerGuard } from '@nestjs/throttler';

// The guard runs twice here (APP_GUARD and this one): each counts every request.
@SkipThrottle({ quiet: true })
@UseGuards(ThrottlerGuard)
@Controller('named')
export class NamedController {
  @Get('twice')
  twice() {
    return 'twice';
  }

  @SkipThrottle({ quiet: true, long: true })
  @Get('short')
  short() {
    return 'short';
  }

  // `long` (sorted after `short`) blocks the second request: the 429 keeps the
  // `short` headers the guard set before it threw.
  @Throttle({ long: { limit: 1 } })
  @Get('kept')
  kept() {
    return 'kept';
  }

  @Throttle({ long: { limit: 5 }, short: { limit: 4, blockDuration: 30_000 } })
  @Get('raised')
  raised() {
    return 'raised';
  }
}
