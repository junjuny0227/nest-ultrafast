import { Controller, Get, Header } from '@nestjs/common';
import { CatsService } from './cats/cats.service';
import { CounterService } from './counter.service';

@Controller()
export class AppController {
  constructor(
    private readonly cats: CatsService,
    private readonly counter: CounterService,
  ) {}

  @Get()
  @Header('Cache-Control', 'no-store')
  root() {
    return `${this.cats.count()} cats, counter at ${this.counter.peek()}`;
  }

  @Get('counter')
  next() {
    return { app: this.counter.next() };
  }
}
