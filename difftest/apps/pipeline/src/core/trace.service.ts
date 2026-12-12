import { Injectable } from '@nestjs/common';

/** What ran, in order: guards, interceptors, pipes and handlers write here. */
@Injectable()
export class TraceService {
  private events: string[] = [];

  add(event: string) {
    this.events.push(event);
  }

  take(): string[] {
    const events = this.events;
    this.events = [];
    return events;
  }
}
