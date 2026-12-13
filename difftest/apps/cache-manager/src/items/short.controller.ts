import { CacheInterceptor, CacheTTL } from '@nestjs/cache-manager';
import { Controller, Get, UseInterceptors } from '@nestjs/common';

// A class TTL: entries of this controller expire at once, unless the handler's own
// TTL wins (`0` means no expiry).
@Controller('short')
@CacheTTL(-1)
@UseInterceptors(CacheInterceptor)
export class ShortController {
  private calls = 0;

  @Get()
  get() {
    this.calls++;
    return { short: this.calls };
  }

  @Get('long')
  @CacheTTL(0)
  long() {
    this.calls++;
    return { long: this.calls };
  }
}
