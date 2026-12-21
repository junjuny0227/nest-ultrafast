import { Module } from '@nestjs/common';
import { APP_GUARD } from '@nestjs/core';
import { ThrottlerGuard, ThrottlerModule, seconds } from '@nestjs/throttler';
import { LimitsController } from './limits.controller';
import { SkippedController } from './skipped.controller';
import { ClassLimitsController } from './class-limits.controller';
import { IpController } from './ip.controller';
import { ErrorsController } from './errors.controller';

const LIMITS = { ttl: seconds(60), limit: 3 };

@Module({
  imports: [ThrottlerModule.forRoot([LIMITS])],
  controllers: [LimitsController, SkippedController, ClassLimitsController, IpController, ErrorsController],
  providers: [{ provide: APP_GUARD, useClass: ThrottlerGuard }],
})
export class AppModule {}
