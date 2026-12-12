import { Inject, Injectable, OnModuleInit } from '@nestjs/common';
import { APP_NAME, EVENTS, PREFIX } from './tokens';

@Injectable()
export class GreetingService implements OnModuleInit {
  constructor(
    @Inject(PREFIX) private readonly prefix: string,
    @Inject(APP_NAME) private readonly appName: string,
    @Inject(EVENTS) private readonly events: string[],
  ) {}

  onModuleInit() {
    this.events.push('greeting init');
  }

  greet(name: string) {
    return `${this.prefix}hello ${name} from ${this.appName}`;
  }
}
