import { Controller, Get, Headers, UnauthorizedException } from '@nestjs/common';

@Controller('headers')
export class HeadersController {
  @Get()
  read(@Headers('X-Token') token: string | undefined, @Headers() all: Record<string, string>) {
    if (token === undefined) {
      throw new UnauthorizedException();
    }
    return { token, accept: all['accept'], cookie: all.cookie, agent: all['user-agent'] };
  }

  @Get('all')
  every(@Headers() all: Record<string, string>) {
    return all;
  }
}
