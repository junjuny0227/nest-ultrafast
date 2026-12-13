import { CacheInterceptor, CacheKey, CacheTTL } from '@nestjs/cache-manager';
import { Controller, Get, HttpCode, NotFoundException, Param, Post, UseInterceptors } from '@nestjs/common';

// Every handler counts its calls: a cache hit answers without running it, so the
// count in a response shows whether it was a hit.
@Controller('items')
@UseInterceptors(CacheInterceptor)
export class ItemsController {
  private calls = 0;

  @Get()
  list() {
    this.calls++;
    return { items: ['a', 'b'], calls: this.calls };
  }

  @Get('text')
  text() {
    this.calls++;
    return `text #${this.calls}`;
  }

  // `null` is never a hit: the interceptor treats a cached `null` as missing.
  @Get('nothing')
  nothing() {
    this.calls++;
    return null;
  }

  // An exception is not stored: only what the handler emits is.
  @Get('missing')
  missing() {
    this.calls++;
    throw new NotFoundException(`missing #${this.calls}`);
  }

  // Stored with a negative TTL: expired before the next request.
  @Get('expired')
  @CacheTTL(-1)
  expired() {
    this.calls++;
    return { expired: this.calls };
  }

  // A fixed key replaces the URL, whatever the method and query.
  @Get('fixed')
  @CacheKey('fixed-key')
  fixed() {
    this.calls++;
    return { fixed: 'get', calls: this.calls };
  }

  @Post('fixed')
  @HttpCode(200)
  @CacheKey('fixed-key')
  postFixed() {
    this.calls++;
    return { fixed: 'post', calls: this.calls };
  }

  @Get(':id')
  one(@Param('id') id: string) {
    this.calls++;
    return { id, calls: this.calls };
  }

  // Only GET is cached.
  @Post()
  create() {
    this.calls++;
    return { created: this.calls };
  }
}
