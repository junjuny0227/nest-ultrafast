import { Module } from '@nestjs/common';
import { ThrottlerModule } from '@nestjs/throttler';
import { LimitsModule } from './limits.module';
import { QuietController } from './quiet.controller';
import { ThrottlerGuard } from '@nestjs/throttler';
import { APP_GUARD } from '@nestjs/core';

@Module({
  imports: [
    ThrottlerModule.forRootAsync({
      useFactory: async () => ({
        // Listed long first: the guard sorts them by `ttl`.
        throttlers: [
          { name: 'long', ttl: 60_000, limit: 3 },
          { name: 'short', ttl: 20_000, limit: 2, blockDuration: 15_000 },
          { name: 'quiet', ttl: 60_000, limit: 1, setHeaders: false },
        ],
        errorMessage: 'Slow down',
        ipv6SubnetPrefix: 48,
      }),
    }),
    LimitsModule,
  ],
  controllers: [QuietController],
  providers: [{ provide: APP_GUARD, useClass: ThrottlerGuard }],
})
export class AppModule {}
