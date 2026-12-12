import { ForbiddenException, Inject, Injectable, OnApplicationBootstrap } from '@nestjs/common';
import { ClockService } from '../core/clock.service';
import { CounterService } from '../counter/counter.service';
import { EVENTS, type Flags } from '../tokens';

@Injectable()
export class OrdersService implements OnApplicationBootstrap {
  @Inject('FLAGS')
  private readonly featureFlags: Flags;

  constructor(
    private readonly counter: CounterService,
    @Inject('COUNTER_LABEL') private readonly counterLabel: string,
    @Inject(EVENTS) private readonly events: string[],
    private readonly clock: ClockService,
  ) {}

  onApplicationBootstrap() {
    this.events.push(`orders bootstrap, beta ${this.featureFlags.beta}`);
  }

  next() {
    return { ...this.counter.next(), tick: this.clock.tick() };
  }

  label() {
    return { label: this.counterLabel };
  }

  flags() {
    if (!this.featureFlags.beta) {
      throw new ForbiddenException(`beta is off (limit ${this.featureFlags.limit})`);
    }
    return this.featureFlags;
  }
}
