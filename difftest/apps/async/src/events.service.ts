import { Injectable } from '@nestjs/common';

@Injectable()
export class EventsService {
  private events: string[] = [];

  add(event: string) {
    this.events.push(event);
  }

  all() {
    return this.events;
  }
}
