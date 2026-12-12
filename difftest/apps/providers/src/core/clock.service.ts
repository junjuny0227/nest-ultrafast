import { Inject, Injectable, OnModuleInit } from '@nestjs/common';
import { EVENTS } from '../tokens';

@Injectable()
export class ClockService implements OnModuleInit {
  private ticks = 0;

  constructor(@Inject(EVENTS) private readonly events: string[]) {}

  onModuleInit() {
    this.events.push('clock init');
  }

  tick() {
    this.ticks++;
    return this.ticks;
  }
}
