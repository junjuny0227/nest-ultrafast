import { Controller, Get, HttpException } from '@nestjs/common';
import { SkipThrottle, ThrottlerException } from '@nestjs/throttler';

@SkipThrottle()
@Controller('errors')
export class ErrorsController {
  @Get('default')
  thrownDefault() {
    throw new ThrottlerException();
  }

  @Get('message')
  thrownMessage() {
    throw new ThrottlerException('Too many tries');
  }

  @Get('caught')
  caught() {
    try {
      throw new ThrottlerException('inner');
    } catch (e) {
      if (e instanceof ThrottlerException) return { throttler: true, http: e instanceof HttpException, status: e.getStatus(), message: e.message };
      return { throttler: false };
    }
  }
}
