import { Body, Controller, Get, Post } from '@nestjs/common';
import * as path from 'node:path';
import { basename, join, posix, resolve } from 'path';

/** The POSIX `node:path` functions, `path.sep`/`delimiter` and `process.cwd()`. */
@Controller('paths')
export class PathsController {
  @Post('call')
  call(@Body() body: { fn: string; args: any[] }) {
    const a = body.args;
    try {
      switch (body.fn) {
        case 'join':
          return a.length === 1 ? path.join(a[0]) : a.length === 2 ? path.join(a[0], a[1]) : a.length === 3 ? join(a[0], a[1], a[2]) : path.join();
        case 'resolve':
          return a.length === 1 ? path.resolve(a[0]) : a.length === 2 ? resolve(a[0], a[1]) : a.length === 3 ? path.resolve(a[0], a[1], a[2]) : path.resolve();
        case 'normalize':
          return path.normalize(a[0]);
        case 'isAbsolute':
          return path.isAbsolute(a[0]);
        case 'dirname':
          return path.dirname(a[0]);
        case 'basename':
          return a.length === 1 ? basename(a[0]) : path.basename(a[0], a[1]);
        case 'extname':
          return path.extname(a[0]);
        default:
          return posix.relative(a[0], a[1]);
      }
    } catch (e) {
      return { threw: e instanceof TypeError ? 'TypeError' : 'other' };
    }
  }

  @Get('cwd')
  cwd() {
    const cwd = process.cwd();
    return {
      name: path.basename(cwd),
      absolute: path.isAbsolute(cwd),
      resolved: path.resolve() === cwd,
      dot: path.resolve('.') === cwd,
      joined: path.join(cwd, 'dist', '..', 'package.json') === path.resolve('package.json'),
      relative: path.relative(cwd, path.join(cwd, 'a', 'b')),
      sep: path.sep,
      delimiter: path.delimiter,
      posixSep: posix.sep,
    };
  }
}
