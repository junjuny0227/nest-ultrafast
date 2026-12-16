import { Body, Controller, Get, Post, Req } from '@nestjs/common';
import type { Request } from 'express';

@Controller()
export class AppController {
  @Get('hello')
  hello() {
    return { hello: 'world' };
  }

  @Get('text')
  text() {
    return 'plain text';
  }

  @Get('cookies')
  cookies(@Req() req: Request) {
    return { cookies: req.cookies, signed: req.signedCookies, secret: typeof req.secret };
  }

  @Get('tag')
  tag(@Req() req: any) {
    return { tag: req.tag };
  }

  @Get('mounted/deep')
  mounted(@Req() req: any) {
    return { tag: req.tag, url: req.url };
  }

  @Get('helmet/page')
  helmetPage() {
    return { page: 'helmet' };
  }

  @Get('custom/page')
  customPage() {
    return 'custom';
  }

  @Post('parsed/echo')
  echo(@Body() body: unknown) {
    return { body };
  }

  @Get('gate')
  gate() {
    return 'open';
  }

  @Post('gate')
  gatePost(@Body() body: unknown) {
    return { body };
  }
}
