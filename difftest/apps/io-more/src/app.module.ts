import { Controller, Get, Module } from '@nestjs/common';
import { APP_GUARD } from '@nestjs/core';
import { ThrottlerGuard, ThrottlerModule } from '@nestjs/throttler';
import { FormsGateway } from './forms.gateway.js';
import { LimitedGateway } from './limited.gateway.js';
import { WatchedGateway } from './watched.gateway.js';

@Controller()
class AppController {
  @Get('limited')
  limited() {
    return 'counted';
  }
}

@Module({
  imports: [ThrottlerModule.forRoot([{ ttl: 600_000, limit: 2 }])],
  controllers: [AppController],
  providers: [LimitedGateway, FormsGateway, WatchedGateway, { provide: APP_GUARD, useClass: ThrottlerGuard }],
})
export class AppModule {}
