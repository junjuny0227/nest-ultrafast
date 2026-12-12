import { DynamicModule, Module } from '@nestjs/common';
import { COUNTER_OPTIONS, CounterOptions } from '../tokens';
import { CounterService } from './counter.service';

@Module({})
export class CounterModule {
  static register(options: CounterOptions): DynamicModule {
    return {
      module: CounterModule,
      providers: [
        { provide: COUNTER_OPTIONS, useValue: options },
        CounterService,
        {
          provide: 'COUNTER_LABEL',
          useFactory: (counter: CounterOptions) => `${counter.name} from ${counter.start}`,
          inject: [COUNTER_OPTIONS],
        },
      ],
      exports: [CounterService, 'COUNTER_LABEL'],
    };
  }
}
