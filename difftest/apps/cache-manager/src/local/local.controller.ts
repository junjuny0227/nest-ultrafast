import { Cache, CacheInterceptor } from '@nestjs/cache-manager';
import { Controller, Get, Param, UseInterceptors } from '@nestjs/common';

@Controller('local')
export class LocalController {
  private calls = 0;

  // Injected by the `Cache` class, an alias of CACHE_MANAGER.
  constructor(private readonly cache: Cache) {}

  @Get()
  @UseInterceptors(CacheInterceptor)
  get() {
    this.calls++;
    return { local: this.calls };
  }

  @Get('peek/:key')
  async peek(@Param('key') key: string) {
    const value = await this.cache.get(key);
    return { key, value: value ?? null };
  }
}
