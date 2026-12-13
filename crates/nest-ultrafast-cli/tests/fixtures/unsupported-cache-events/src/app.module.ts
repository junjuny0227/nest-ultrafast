import { CacheInterceptor, CacheKey, CacheModule, CacheTTL } from '@nestjs/cache-manager';
import { Controller, Get, Injectable, Module, UseInterceptors } from '@nestjs/common';
import { EventEmitter2, EventEmitterModule, EventEmitterReadinessWatcher, OnEvent } from '@nestjs/event-emitter';

const seconds = 5;

@Controller()
@UseInterceptors(new CacheInterceptor({} as never, {} as never))
export class AppController {
  @Get()
  @CacheTTL(() => seconds)
  @CacheKey(seconds as never)
  get() {
    return 'x';
  }
}

@Injectable()
export class Listener {
  constructor(private readonly watcher: EventEmitterReadinessWatcher, private readonly events: EventEmitter2) {}

  @OnEvent(['a', 'b'])
  both() {}

  @OnEvent('c', { async: true, suppressErrors: false, nextTick: true })
  later() {}

  count() {
    return this.events.listenerCount('c');
  }
}

@Module({
  imports: [
    CacheModule.register({ ttl: '5s' as never, stores: [], max: 10 }),
    CacheModule.registerAsync({ useFactory: () => ({}) }),
    EventEmitterModule.forRoot({ wildcard: true, global: false }),
  ],
  controllers: [AppController],
  providers: [Listener],
})
export class AppModule {}
