import { Controller, Get, Post } from '@nestjs/common';
import { Throttle, minutes, seconds } from '@nestjs/throttler';

const STRICT = { default: { limit: 1, ttl: minutes(1) } };

@Controller('limits')
export class LimitsController {
  // The module's throttler: 3 a minute.
  @Get('default')
  byDefault() {
    return { route: 'default' };
  }

  @Post('default')
  byDefaultPost() {
    return { route: 'default-post' };
  }

  @Throttle(STRICT)
  @Get('strict')
  strict() {
    return 'strict';
  }

  // Blocked for 5 s once over the limit (`Retry-After: 5`).
  @Throttle({ default: { limit: 2, ttl: 60_000, blockDuration: seconds(5) } })
  @Get('blocked')
  blocked() {
    return 'blocked';
  }

  // Only `limit` here: `ttl` comes from the module.
  @Throttle({ default: { limit: 4 } })
  @Get('higher')
  higher() {
    return 'higher';
  }

  // A throttler name the module does not configure: ignored.
  @Throttle({ other: { limit: 1, ttl: 1000 } })
  @Get('unknown-name')
  unknownName() {
    return 'unknown-name';
  }
}
