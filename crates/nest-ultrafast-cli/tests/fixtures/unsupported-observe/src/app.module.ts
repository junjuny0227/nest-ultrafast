import { Controller, Get, Injectable, Module } from '@nestjs/common';
import { Objective, TracerService, createObserveModule, defaultTraceIdGenerator } from '@nestjs/observe';

export const { ObserveModule, ObserveInstrument } = createObserveModule({ attachTraceIdToLogs: false });
export const observe = createObserveModule();
const generated = defaultTraceIdGenerator({});

@Injectable()
export class Traced {
  constructor(private readonly tracer: TracerService) {}
}

@Controller()
export class AppController {
  @Get()
  @Objective({ availability: 99.9 })
  get() {
    return generated;
  }
}

@Module({
  imports: [
    ObserveModule.forRoot({
      appKey: 'pk_live_123',
      appSecret: process.env.OBSERVE_APP_SECRET,
      serviceId: 'fixture',
      endpoint: 'http://127.0.0.1:9',
      debug: true,
    }),
    ObserveModule.forRootAsync({ useFactory: () => ({ serviceId: 'x' }) }),
  ],
  controllers: [AppController],
  providers: [Traced],
})
export class AppModule {}
