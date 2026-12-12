import { Injectable, OnApplicationBootstrap, OnModuleInit } from '@nestjs/common';
import { EventsService } from './events.service';

// Both services sit on the same hierarchy level of one module, so Nest starts their
// hooks together (`Promise.all`) and their awaits interleave.

@Injectable()
export class AlphaService implements OnModuleInit, OnApplicationBootstrap {
  constructor(private readonly events: EventsService) {}

  async onModuleInit() {
    this.events.add('alpha init 1');
    await null;
    this.events.add('alpha init 2');
    await Promise.resolve();
    this.events.add('alpha init 3');
  }

  async onApplicationBootstrap() {
    this.events.add('alpha bootstrap');
  }
}

@Injectable()
export class BetaService implements OnModuleInit, OnApplicationBootstrap {
  constructor(private readonly events: EventsService) {}

  async onModuleInit() {
    this.events.add('beta init 1');
    await this.settle();
    this.events.add('beta init 2');
  }

  onApplicationBootstrap() {
    this.events.add('beta bootstrap');
    console.log('beta bootstrapped', { events: this.events.all() });
  }

  async settle() {
    await null;
    return 'settled';
  }
}
