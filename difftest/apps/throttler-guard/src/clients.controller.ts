import { Controller, Get } from '@nestjs/common';
import { Throttle } from '@nestjs/throttler';

@Controller('clients')
export class ClientsController {
  @Get('a')
  a() {
    return 'a';
  }

  @Get('b')
  b() {
    return 'b';
  }

  @Throttle({ default: { limit: 4 } })
  @Get('roomy')
  roomy() {
    return 'roomy';
  }
}
