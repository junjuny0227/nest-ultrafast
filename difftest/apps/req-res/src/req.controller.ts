import { Body, Controller, Get, Param, Post, Query, Req, Request, UseGuards } from '@nestjs/common';
import type { Request as ExpressRequest } from 'express';
import { UserGuard } from './user.guard';

type WithUser = ExpressRequest & { user?: { id: number; name: string }; seen?: number };

@Controller('req')
export class ReqController {
  @Get('info/:id')
  info(@Req() req: ExpressRequest) {
    return {
      method: req.method,
      url: req.url,
      originalUrl: req.originalUrl,
      path: req.path,
      params: req.params,
      query: req.query,
      custom: req.get('X-Custom'),
      lower: req.header('x-custom'),
      referer: req.get('Referer'),
      referrer: req.header('referrer'),
      missing: req.get('x-missing'),
      raw: req.headers['x-custom'],
    };
  }

  @Post('body')
  body(@Req() req: ExpressRequest, @Body('name') name: string) {
    return { body: req.body, type: req.get('content-type'), name };
  }

  @Get('user')
  @UseGuards(UserGuard)
  user(@Request() req: WithUser) {
    req.seen = 1;
    return { user: req.user, seen: req.seen, path: req.path };
  }

  @Get('mixed/:id')
  mixed(@Param('id') id: string, @Req() req: ExpressRequest, @Query('q') q: string) {
    return `${id}:${req.params.id}:${q}:${req.path}:${req.method}`;
  }

  @Get('async')
  async later(@Req() req: ExpressRequest) {
    await Promise.resolve();
    if (req.query.fail) return req.get('accept') ?? 'none';
    return [req.path, req.originalUrl];
  }
}
