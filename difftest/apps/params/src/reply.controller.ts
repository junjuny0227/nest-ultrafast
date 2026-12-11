import { Controller, Get, Header, HttpCode, HttpStatus, Param, ParseIntPipe, Post } from '@nestjs/common';

@Controller('reply')
export class ReplyController {
  @Post('accepted')
  @HttpCode(HttpStatus.ACCEPTED)
  accepted() {
    return { queued: true };
  }

  @Get('ok-post-code')
  @HttpCode(201)
  created() {
    return 'created';
  }

  @Get('headers')
  @Header('Cache-Control', 'no-store')
  @Header('X-Custom', 'top')
  @Header('X-Custom', 'bottom')
  @Header('X-Powered-By', 'nest-ultrafast?')
  headers() {
    return 'with headers';
  }

  @Get('header-on-error/:n')
  @Header('X-Trace', 'kept')
  @HttpCode(202)
  headerOnError(@Param('n', ParseIntPipe) n: number) {
    return n;
  }

  @Get('null')
  returnsNull() {
    return null;
  }

  @Get('nothing')
  returnsNothing() {}

  @Get('reset')
  @HttpCode(205)
  reset() {
    return 'reset';
  }
}
