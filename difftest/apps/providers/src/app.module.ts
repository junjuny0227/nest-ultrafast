import { Module } from '@nestjs/common';
import { AppController } from './app.controller';
import { CoreModule } from './core/core.module';
import { FlagsModule } from './flags/flags.module';
import { GreetingService } from './greeting.service';
import { HooksModule } from './hooks/hooks.module';
import { LoggerService } from './logger/logger.service';
import { LoudLogger } from './logger/loud-logger';
import { OrdersModule } from './orders/orders.module';
import { AppConfig, CONFIG, PREFIX } from './tokens';
import { UsersModule } from './users/users.module';

@Module({
  imports: [CoreModule, FlagsModule.forRoot({ beta: false, limit: 2 }), UsersModule, OrdersModule, HooksModule],
  controllers: [AppController],
  providers: [
    { provide: CONFIG, useValue: { env: 'test', retries: 3, tags: ['a', 'b'] } },
    { provide: PREFIX, useFactory: (config: AppConfig) => `${config.env}:`, inject: [CONFIG] },
    {
      provide: 'ANSWER',
      useFactory: async () => {
        const half = await Promise.resolve(21);
        return half * 2;
      },
    },
    {
      provide: 'SUMMARY',
      useFactory: (config: AppConfig, answer: number, missing: string | undefined) => ({
        env: config.env,
        answer,
        missing: missing ?? null,
      }),
      inject: [CONFIG, 'ANSWER', { token: 'NOT_THERE', optional: true }],
    },
    { provide: LoggerService, useClass: LoudLogger },
    { provide: 'LOGGER_ALIAS', useExisting: LoggerService },
    { provide: 'CONFIG_ALIAS', useExisting: CONFIG },
    GreetingService,
  ],
})
export class AppModule {}
