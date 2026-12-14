import { Controller, Get } from '@nestjs/common';
import type { Greeting } from '../../shared/greeting';

@Controller()
export class AppController {
  @Get()
  getHello(): Greeting {
    return 'Hello World!';
  }
}
