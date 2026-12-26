import {
  BadRequestException,
  CanActivate,
  Controller,
  Delete,
  ForbiddenException,
  Get,
  Header,
  HttpCode,
  HttpException,
  Injectable,
  Patch,
  Post,
  Put,
  UseGuards,
} from '@nestjs/common';

@Injectable()
class DenyGuard implements CanActivate {
  canActivate(): boolean {
    return false;
  }
}

/** Every kind of value Nest passes to `reply.send()`. */
@Controller('reply')
export class ReplyController {
  @Get('text')
  text() {
    return 'Hello, Fastify! \u00e9 \u{1f98a}';
  }

  @Get('empty')
  empty() {
    return '';
  }

  @Get('number')
  number() {
    return 42.5;
  }

  @Get('zero')
  zero() {
    return 0;
  }

  @Get('true')
  yes() {
    return true;
  }

  @Get('false')
  no() {
    return false;
  }

  @Get('null')
  none() {
    return null;
  }

  @Get('undefined')
  nothing() {}

  @Get('object')
  object() {
    return { a: 1, b: undefined, c: [undefined, null, 'x'], d: { e: 'é' } };
  }

  @Get('array')
  array() {
    return [1, 'two', null];
  }

  @Get('promise')
  async promise() {
    return { later: await Promise.resolve('yes') };
  }

  @Get('nan')
  nan() {
    return Number('x');
  }

  @Post('text')
  create() {
    return 'created';
  }

  @Post('object')
  createObject() {
    return { created: true };
  }

  @Post('undefined')
  createNothing() {}

  @Put('object')
  put() {
    return { put: true };
  }

  @Patch('object')
  patch() {
    return { patch: true };
  }

  @Delete('object')
  remove() {
    return { deleted: true };
  }

  @Get('no-content')
  @HttpCode(204)
  noContent() {
    return { dropped: true };
  }

  @Get('no-content-undefined')
  @HttpCode(204)
  noContentUndefined() {}

  @Get('reset')
  @HttpCode(205)
  reset() {
    return { dropped: true };
  }

  @Get('not-modified')
  @HttpCode(304)
  notModified() {
    return 'dropped?';
  }

  @Get('teapot')
  @HttpCode(418)
  teapot() {
    return { short: true };
  }

  @Get('header')
  @Header('X-Trace', 'on')
  @Header('Cache-Control', 'no-store')
  header() {
    return 'with headers';
  }

  @Get('header-undefined')
  @Header('X-Trace', 'on')
  headerUndefined() {}

  @Get('cookies')
  @Header('Set-Cookie', 'a=1')
  @Header('Set-Cookie', 'b=2')
  cookies() {
    return 'two';
  }

  @UseGuards(DenyGuard)
  @Get('header-forbidden')
  @Header('X-Trace', 'on')
  headerForbidden() {
    return 'never';
  }

  @Get('throw-http')
  throwHttp() {
    throw new BadRequestException(['a', 'b'], 'described');
  }

  @Get('throw-text')
  throwText() {
    throw new HttpException('plain', 409);
  }

  @Get('throw-object')
  throwObject() {
    throw new HttpException({ custom: 1 }, 422);
  }

  @Get('throw-error')
  @Header('X-Trace', 'on')
  throwError() {
    throw new Error('boom');
  }
}
