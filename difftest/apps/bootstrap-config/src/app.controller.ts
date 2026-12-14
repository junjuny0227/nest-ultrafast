import { Controller, Get, Param } from '@nestjs/common';
import { GreetingService } from './greeting.service.js';

@Controller('greetings')
export class AppController {
  constructor(private readonly greetings: GreetingService) {}

  // What the bootstrap's calls left in the provider `app.get()` returned: the same
  // instance as the one injected here.
  @Get()
  all() {
    return this.greetings.all();
  }

  @Get(':who')
  greet(@Param('who') who: string) {
    return { message: this.greetings.greet(who), count: this.greetings.count() };
  }
}
