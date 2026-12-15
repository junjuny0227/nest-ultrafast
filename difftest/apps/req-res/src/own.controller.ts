import { BadRequestException, Controller, ForbiddenException, Get, Header, Param, Post, Res } from '@nestjs/common';
import type { Response } from 'express';

@Controller('own')
export class OwnController {
  @Get('json')
  json(@Res() res: Response) {
    res.status(201).json({ a: 1 });
  }

  @Post('json-default')
  jsonDefault(@Res() res: Response) {
    res.json({ created: true });
  }

  @Get('json-undefined')
  jsonUndefined(@Res() res: Response) {
    res.json(undefined);
  }

  @Get('send-text')
  sendText(@Res() res: Response) {
    res.send('<b>hi</b>');
  }

  @Get('send-object')
  sendObject(@Res() res: Response) {
    res.send({ a: [1, 'two'] });
  }

  @Get('send-number')
  sendNumber(@Res() res: Response) {
    res.send(42);
  }

  @Get('send-null')
  sendNull(@Res() res: Response) {
    res.send(null);
  }

  @Get('send-nothing')
  sendNothing(@Res() res: Response) {
    res.send();
  }

  @Get('send-type')
  sendType(@Res() res: Response) {
    res.set('Content-Type', 'text/plain').send('x');
  }

  @Get('send-raw-type')
  sendRawType(@Res() res: Response) {
    res.setHeader('Content-Type', 'Text/Plain; Charset=latin1; a=b');
    res.send('x');
  }

  @Get('send-etag')
  sendEtag(@Res() res: Response) {
    res.setHeader('ETag', '"fixed"');
    res.send('x');
  }

  @Get('end')
  end(@Res() res: Response) {
    res.status(204).end();
  }

  @Get('end-text')
  endText(@Res() res: Response) {
    res.end('raw text');
  }

  @Get('end-empty')
  endEmpty(@Res() res: Response) {
    res.end();
  }

  @Get('redirect')
  redirect(@Res() res: Response) {
    res.redirect('/target?x=1 2&y=<z>');
  }

  @Get('redirect-301')
  redirect301(@Res() res: Response) {
    res.redirect(301, 'https://example.com/a b');
  }

  @Get('redirect-vary')
  redirectVary(@Res() res: Response) {
    res.setHeader('Vary', 'Origin');
    res.redirect(307, '/next');
  }

  @Get('send-status')
  sendStatus(@Res() res: Response) {
    res.sendStatus(418);
  }

  @Get('send-status-odd')
  sendStatusOdd(@Res() res: Response) {
    res.sendStatus(299);
  }

  @Get('return')
  returned(@Res() res: Response) {
    return res.json({ returned: true });
  }

  @Get('after')
  async after(@Res() res: Response) {
    res.json({ first: true });
    await Promise.resolve();
    throw new BadRequestException('too late');
  }

  @Get('throw-before')
  throwBefore(@Res() res: Response) {
    res.setHeader('X-Own', '1');
    throw new ForbiddenException();
  }

  @Get('route-header')
  @Header('Cache-Control', 'none')
  routeHeader(@Res() res: Response) {
    res.json([1]);
  }

  @Get('cond/:n')
  cond(@Param('n') n: string, @Res() res: Response) {
    if (n === '1') {
      return res.json({ one: true });
    }
    res.status(400).send('bad ' + n);
  }

  @Get('async-send')
  async asyncSend(@Res() res: Response) {
    await Promise.resolve();
    res.cookie('done', 'yes').status(202).json({ later: true });
  }

  @Get('cookie-send')
  cookieSend(@Res() res: Response) {
    res.cookie('a', '1').cookie('b', '2', { sameSite: true }).clearCookie('c').send('cookies');
  }
}
