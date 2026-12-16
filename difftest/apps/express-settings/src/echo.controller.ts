import { Body, Controller, Get, Ip, Post, Query, Req } from '@nestjs/common';
import type { RawBodyRequest } from '@nestjs/common';
import type { Request } from 'express';

@Controller()
export class EchoController {
  @Get('whoami')
  whoami(@Ip() ip: string, @Req() req: Request) {
    return { ip, ips: req.ips, protocol: req.protocol, secure: req.secure, hostname: req.hostname };
  }

  @Get('text')
  text(@Query('n') n?: string) {
    return `text ${n ?? 'none'}`;
  }

  @Post('echo')
  echo(@Body() body: unknown, @Req() req: RawBodyRequest<Request>) {
    const raw = req.rawBody;
    return { body, type: typeof body, raw: raw ? { length: raw.length, hex: raw.toString('hex') } : null };
  }

  @Post('hooks/in')
  hook(@Body() body: unknown, @Req() req: RawBodyRequest<Request>) {
    const raw = req.rawBody;
    return { hook: body, raw: raw ? raw.length : null };
  }
}
