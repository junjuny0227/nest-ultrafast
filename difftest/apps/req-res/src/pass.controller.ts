import { BadRequestException, Controller, Get, Header, HttpCode, NotFoundException, Post, Res } from '@nestjs/common';
import type { Response } from 'express';

@Controller('pass')
export class PassController {
  @Get('status')
  status(@Res({ passthrough: true }) res: Response) {
    res.status(202);
    return { ok: true };
  }

  @Post('code')
  @HttpCode(202)
  code(@Res({ passthrough: true }) res: Response) {
    res.status(203);
    return 'changed';
  }

  @Get('headers')
  @Header('Cache-Control', 'no-store')
  headers(@Res({ passthrough: true }) res: Response) {
    res.setHeader('X-One', 'a');
    res.set('X-Two', 'b');
    res.header('X-Three', 'c');
    res.setHeader('X-Num', 5);
    res.setHeader('cache-control', 'private');
    return 'text';
  }

  @Get('type-txt')
  typeTxt(@Res({ passthrough: true }) res: Response) {
    res.type('txt');
    return 'plain text';
  }

  @Get('type-json')
  typeJson(@Res({ passthrough: true }) res: Response) {
    res.type('json');
    return 'a string';
  }

  @Get('content-type')
  contentType(@Res({ passthrough: true }) res: Response) {
    res.setHeader('Content-Type', 'text/csv');
    return 'a,b';
  }

  @Get('set-content-type')
  setContentType(@Res({ passthrough: true }) res: Response) {
    res.set('Content-Type', 'application/xml');
    return '<a/>';
  }

  @Get('cookie')
  cookie(@Res({ passthrough: true }) res: Response) {
    res.cookie('sid', 'abc 1', { httpOnly: true, sameSite: 'lax' });
    res.cookie('obj', { a: 1 });
    res.cookie('n', 42, { path: '/pass', secure: true, priority: 'high' });
    res.clearCookie('old', { path: '/x' });
    return { done: true };
  }

  @Get('cookie-age')
  cookieAge(@Res({ passthrough: true }) res: Response) {
    res.cookie('t', 'v', { maxAge: 61500, domain: 'example.com', partitioned: true, secure: true });
    return 'ok';
  }

  @Get('throw')
  throws(@Res({ passthrough: true }) res: Response) {
    res.setHeader('X-Before', '1');
    res.status(201);
    throw new NotFoundException('gone');
  }

  @Get('throw-text')
  throwText(@Res({ passthrough: true }) res: Response) {
    res.type('html');
    throw new BadRequestException();
  }

  @Get('error-body')
  errorBody(@Res({ passthrough: true }) res: Response) {
    res.type('txt');
    return { statusCode: 404, message: 'x' };
  }

  @Get('invalid-status')
  invalidStatus(@Res({ passthrough: true }) res: Response) {
    res.status(99);
    return 'never';
  }

  @Get('fraction')
  fraction(@Res({ passthrough: true }) res: Response) {
    res.status(200.5);
    return 'never';
  }

  @Get('async')
  async later(@Res({ passthrough: true }) res: Response) {
    await Promise.resolve();
    res.status(201).setHeader('X-Later', 'yes');
    return [1, 2];
  }

  @Get('empty')
  empty(@Res({ passthrough: true }) res: Response) {
    res.status(200);
    return null;
  }
}
