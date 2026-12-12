import { Inject, Injectable, OnModuleInit } from '@nestjs/common';
import { COUNTER_OPTIONS, type CounterOptions, EVENTS } from '../tokens';

@Injectable()
export class CounterService implements OnModuleInit {
  private value = 0;

  constructor(
    @Inject(COUNTER_OPTIONS) private readonly options: CounterOptions,
    @Inject(EVENTS) private readonly events: string[],
  ) {}

  onModuleInit() {
    this.value = this.options.start;
    this.events.push(`counter ${this.options.name} init at ${this.value}`);
  }

  next() {
    this.value += this.options.step ?? 1;
    return { name: this.options.name, value: this.value };
  }
}
