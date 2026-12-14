import { Body, Controller, Get, Param, Post } from '@nestjs/common';
import { StartupService } from './startup.service';

@Controller('forms')
export class FormsController {
  constructor(private readonly startup: StartupService) {}

  @Get()
  events() {
    return { events: this.startup.snapshot(), suffix: process.env.GREETING_SUFFIX ?? null };
  }

  @Get(':name')
  named(@Param('name') name: string) {
    return `form ${name}`;
  }

  @Post('echo')
  echo(@Body() body: unknown) {
    return { received: body };
  }
}
