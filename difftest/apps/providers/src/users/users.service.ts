import { Inject, Injectable, OnModuleInit } from '@nestjs/common';
import { ClockService } from '../core/clock.service';
import { CounterService } from '../counter/counter.service';
import { EVENTS, type Flags } from '../tokens';

@Injectable()
export class UsersService implements OnModuleInit {
  constructor(
    private readonly counter: CounterService,
    @Inject('COUNTER_LABEL') private readonly counterLabel: string,
    @Inject('FLAGS') private readonly featureFlags: Flags,
    @Inject(EVENTS) private readonly events: string[],
    private readonly clock: ClockService,
  ) {}

  onModuleInit() {
    this.events.push('users init');
  }

  next() {
    return { ...this.counter.next(), tick: this.clock.tick() };
  }

  label() {
    return { label: this.counterLabel };
  }

  flags() {
    return this.featureFlags;
  }
}
