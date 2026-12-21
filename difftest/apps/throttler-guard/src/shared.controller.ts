import { Controller, Get } from '@nestjs/common';
import { Throttle } from '@nestjs/throttler';

@Controller('shared')
export class SharedController {
  private served = 0;

  // Concurrent requests: the body numbers them in the order the guard let them through.
  @Throttle({ default: { limit: 3, ttl: 60_000 } })
  @Get('burst')
  burst() {
    this.served++;
    return { served: this.served };
  }
}
