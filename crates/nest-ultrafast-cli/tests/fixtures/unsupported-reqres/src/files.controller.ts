import { Controller, Get, Req, Res } from '@nestjs/common';
import type { Request, Response } from 'express';

const flag = true;

@Controller('files')
export class FilesController {
  @Get('file')
  file(@Res() res: Response) {
    res.sendFile('/etc/hosts');
  }

  @Get('pass-json')
  passJson(@Res({ passthrough: true }) res: Response) {
    res.json({ a: 1 });
  }

  @Get('value')
  value(@Res() res: Response) {
    const r = res.status(200);
    r.end();
  }

  @Get('ip')
  ip(@Req() req: Request) {
    return req.subdomains;
  }

  @Get('pass-on')
  passOn(@Res() res: Response) {
    return this.send(res);
  }

  @Get('dynamic-type')
  dynamicType(@Req() req: Request, @Res() res: Response) {
    res.set('Content-Type', req.path).end();
  }

  @Get('dynamic-status')
  dynamicStatus(@Res() res: Response) {
    const code = 301;
    res.redirect(code, '/x');
  }

  @Get('flag')
  flagged(@Res({ passthrough: flag }) res: Response) {
    return 'x';
  }

  @Get('signed')
  signed(@Res() res: Response) {
    res.cookie('a', 'b', { signed: true }).end();
  }

  @Get('buffer')
  buffer(@Res() res: Response) {
    res.send(new Uint16Array([1]));
  }

  @Get('chained')
  chained(@Res() res: Response) {
    res.json({ a: 1 }).status(200);
  }

  @Get('length')
  length(@Res() res: Response) {
    res.setHeader('Content-Length', 5);
    res.end('hello');
  }

  @Get('get-name')
  getName(@Req() req: Request) {
    const name = 'x-a';
    return req.get(name);
  }

  @Get('pass-return')
  passReturn(@Res({ passthrough: true }) res: Response) {
    return res.status(201);
  }

  send(res: Response) {
    return 1;
  }
}
