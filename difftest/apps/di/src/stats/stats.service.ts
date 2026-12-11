import { Injectable, OnApplicationBootstrap, OnModuleInit } from '@nestjs/common';
import { CatsService } from '../cats/cats.service';
import { LoggerService } from '../core/logger.service';
import { CounterService } from '../counter.service';

@Injectable()
export class StatsService implements OnModuleInit, OnApplicationBootstrap {
  private hits = 0;
  private history: number[] = [];

  constructor(
    private readonly cats: CatsService,
    private readonly logger: LoggerService,
    private readonly counter: CounterService,
  ) {}

  onModuleInit() {
    this.logger.log(`stats ready with ${this.cats.count()} cats`);
  }

  async onApplicationBootstrap() {
    this.logger.log('application bootstrapped');
  }

  hit() {
    const before = this.hits++;
    this.history.push(before);
    return { before, after: this.hits, counter: this.counter.next() };
  }

  summary() {
    return { cats: this.cats.count(), hits: this.hits, history: this.history, counter: this.counter.peek() };
  }

  logs() {
    return this.logger.all();
  }

  math(a: number, b: number) {
    let n = a;
    const post = n++;
    const pre = ++n;
    n -= b;
    return {
      sum: a + b,
      difference: a - b,
      product: a * b,
      quotient: a / b,
      remainder: a % b,
      less: a < b,
      lessOrEqual: a <= b,
      greater: a > b,
      greaterOrEqual: a >= b,
      post,
      pre,
      n,
    };
  }
}
