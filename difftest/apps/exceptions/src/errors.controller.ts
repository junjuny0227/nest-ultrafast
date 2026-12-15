import { Controller, Get, Param } from '@nestjs/common';
import { ExceptionsService } from './exceptions.service';

/** Errors that reach Nest: an HttpException answers itself, anything else a 500. */
@Controller('errors')
export class ErrorsController {
  constructor(private readonly service: ExceptionsService) {}

  @Get('sync/:code')
  sync(@Param('code') code: string) {
    return this.service.nested(code);
  }

  @Get('async/:code')
  async later(@Param('code') code: string) {
    return this.service.failLater(code);
  }

  @Get('direct')
  direct() {
    throw new Error('thrown by the handler');
  }
}
