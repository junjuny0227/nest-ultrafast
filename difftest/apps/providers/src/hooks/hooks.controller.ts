import { Controller, Get } from '@nestjs/common';
import { ORDER } from './order';

@Controller('hooks')
export class HooksController {
  @Get('order')
  order() {
    return ORDER;
  }
}
