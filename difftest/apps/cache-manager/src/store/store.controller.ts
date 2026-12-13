import { CACHE_MANAGER, type Cache } from '@nestjs/cache-manager';
import { Body, Controller, Delete, Get, Inject, Param, Post } from '@nestjs/common';

// The global cache itself: what the interceptors stored is readable by its key
// (the URL, prefix and query included), and deleting it makes the next GET a miss.
@Controller('store')
export class StoreController {
  constructor(@Inject(CACHE_MANAGER) private readonly cache: Cache) {}

  @Get(':key')
  async read(@Param('key') key: string) {
    const value = await this.cache.get(key);
    return { key, value: value ?? null };
  }

  @Post(':key')
  async write(@Param('key') key: string, @Body() body: { value: unknown; ttl?: number }) {
    const stored = await this.cache.set(key, body.value, body.ttl);
    return { stored };
  }

  @Delete()
  async clear() {
    const cleared = await this.cache.clear();
    return { cleared };
  }

  @Delete(':key')
  async remove(@Param('key') key: string) {
    const removed = await this.cache.del(key);
    return { removed };
  }
}
