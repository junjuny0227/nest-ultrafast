import { HttpException, Injectable, Logger } from '@nestjs/common';
import { Interval, Timeout } from '@nestjs/schedule';

/** Jobs that throw: Nest's wrapper logs each error with `new Logger('Scheduler')`. */
@Injectable()
export class ErrorsService {
  private readonly logger = new Logger('Errors');
  private ticks = 0;

  @Timeout(100)
  error() {
    this.logger.log('throwing an Error');
    throw new Error('boom from a timeout');
  }

  @Timeout(300)
  sync() {
    this.logger.warn('a timeout that ends normally');
  }

  @Timeout(500)
  async http() {
    await Promise.resolve();
    throw new HttpException({ reason: 'teapot' }, 418);
  }

  @Timeout(700)
  v8() {
    const missing: any = undefined;
    return missing.id;
  }

  @Interval('every-200', 200)
  interval() {
    this.ticks += 1;
    if (this.ticks > 3) return;
    this.logger.log(`interval tick ${this.ticks}`);
    if (this.ticks === 2) throw new Error('the second tick fails');
  }
}
