import { Controller, Get, Query } from '@nestjs/common';

@Controller('info')
export class InfoController {
  @Get()
  info(@Query('name') name?: string) {
    return { app: process.env['APP_NAME'] || 'imported', name: name ?? null };
  }

  @Get('plain')
  plain() {
    return 'imported bootstrap';
  }
}
