import { Injectable } from '@nestjs/common';

/** Listed in two modules: each module gets its own instance. */
@Injectable()
export class CounterService {
  private count = 0;

  next() {
    this.count += 1;
    return this.count;
  }

  peek() {
    return this.count;
  }
}
