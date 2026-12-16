import { Body, Controller, Get, Ip, Post, Query, Req } from '@nestjs/common';
import type { RawBodyRequest } from '@nestjs/common';
import type { Request } from 'express';

@Controller()
export class DefaultsController {
  @Get('whoami')
  whoami(@Ip() ip: string, @Req() req: Request) {
    return { ip, ips: req.ips, protocol: req.protocol, secure: req.secure, hostname: req.hostname };
  }

  @Get('query')
  query(@Query() query: Record<string, unknown>, @Query('a') a: unknown) {
    return { query, a: a ?? null };
  }

  @Post('other')
  other(@Body() body: unknown, @Req() req: RawBodyRequest<Request>) {
    return { body: body ?? null, type: typeof body, raw: req.rawBody ? req.rawBody.length : null };
  }

  @Post('echo')
  echo(@Body() body: unknown, @Req() req: RawBodyRequest<Request>) {
    const raw = req.rawBody;
    return { body: body ?? null, type: typeof body, raw: raw ? raw.toString('hex') : null };
  }
}
