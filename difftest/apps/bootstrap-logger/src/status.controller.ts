import { Controller, Get } from '@nestjs/common';

@Controller()
export class StatusController {
  @Get('status')
  status() {
    return { ok: true };
  }
}
