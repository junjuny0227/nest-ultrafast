import { Controller, Get } from '@nestjs/common';

@Controller('cats')
export class CatsController {
  @Get()
  findAll() {
    return ['Tom', 'Garfield'];
  }

  @Get('count')
  count() {
    return 2;
  }

  // Registered after `count`, so Express never reaches it: the first match wins.
  @Get('count')
  countAgain() {
    return 'unreachable';
  }
}
