import { Global, Module } from '@nestjs/common';
import { APP_NAME, EVENTS } from '../tokens';
import { ClockService } from './clock.service';

@Global()
@Module({
  providers: [
    { provide: APP_NAME, useValue: 'providers-app' },
    { provide: EVENTS, useValue: [] as string[] },
    ClockService,
  ],
  exports: [APP_NAME, EVENTS, ClockService],
})
export class CoreModule {}
