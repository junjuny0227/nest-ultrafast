import { Controller, Get } from '@nestjs/common';

@Controller()
export class AppController {
  @Get()
  root() {
    return 'api root';
  }

  @Get('hello')
  hello() {
    return { hello: 'world' };
  }

  // Excluded from the global prefix: served at /health, before public/health.
  @Get('health')
  health() {
    return 'ok';
  }
}
