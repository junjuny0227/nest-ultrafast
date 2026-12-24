import {
  BadRequestException,
  Body,
  CallHandler,
  Controller,
  ExecutionContext,
  Get,
  Header,
  HttpCode,
  Injectable,
  NestInterceptor,
  Param,
  ParseIntPipe,
  Post,
  Query,
  Render,
  UseInterceptors,
} from '@nestjs/common';
import { map, Observable } from 'rxjs';
import { PagesService } from './pages.service';

@Injectable()
export class SignedInterceptor implements NestInterceptor {
  intercept(context: ExecutionContext, next: CallHandler): Observable<unknown> {
    return next.handle().pipe(map((data: object) => ({ ...data, q: 'from the interceptor' })));
  }
}

@Controller()
export class PagesController {
  constructor(private readonly pages: PagesService) {}

  @Get('escape')
  @Render('escape')
  escape(@Query('q') q: string) {
    return { q, layout: false };
  }

  @Get('values')
  @Render('values')
  values() {
    return {
      layout: false,
      zero: 0,
      minus: -0,
      not: NaN,
      big: 1e21,
      yes: true,
      no: false,
      nothing: null,
      missing: undefined,
      empty: '',
      list: [1, null, 'x<y', [2, 3]],
      none: [],
      object: { a: 1, nested: { deep: 'deep' }, 'odd name': 'odd' },
      one: 1,
      two: 2,
    };
  }

  @Get('items/:id')
  @Render('items')
  async items(@Param('id', ParseIntPipe) id: number) {
    return this.pages.load(`#${id}`);
  }

  @Get('kept')
  @Render('kept.hbs')
  kept() {
    return this.pages.kept();
  }

  @Get('kept/json')
  keptJson() {
    return this.pages.current();
  }

  @Get('undefined')
  @Render('escape')
  nothing() {}

  @Get('zero')
  @Render('escape')
  zero() {
    return 0;
  }

  @Get('text')
  @Render('escape')
  text() {
    return 'text';
  }

  @Get('number')
  @Render('escape')
  number() {
    return 5;
  }

  @Post('created')
  @Render('escape')
  created(@Body('q') q: string) {
    return { q, layout: false };
  }

  @Get('teapot')
  @HttpCode(418)
  @Header('X-Page', 'teapot')
  @Header('Cache-Control', 'no-store')
  @Render('escape')
  teapot() {
    return { q: 'teapot' };
  }

  @Get('intercepted')
  @UseInterceptors(SignedInterceptor)
  @Render('escape')
  intercepted() {
    return { layout: false };
  }

  @Get('missing')
  @Header('X-Page', 'missing')
  @Render('no/such-view')
  missing() {
    return {};
  }

  @Get('bad-request')
  @Header('X-Page', 'bad')
  @Render('escape')
  badRequest() {
    throw new BadRequestException('no page');
  }

  @Get('error')
  @Render('escape')
  async error() {
    await Promise.resolve();
    throw new Error('the handler failed');
  }

  @Get('shared')
  @Render('shared-only')
  shared() {
    return { layout: 'bare' };
  }

  @Get('folder')
  @Render('folder')
  folder() {
    return { layout: '' };
  }

  @Get('nested')
  @Render('nested/page')
  nested() {
    return { layout: 'bare.hbs', q: 'nested' };
  }

  @Get('no-layout')
  @Render('escape')
  noLayout() {
    return { layout: 'no-such-layout' };
  }

  @Get('settings')
  @Render('escape')
  settings() {
    return { settings: 'mine' };
  }

  @Get('changing')
  @Render('changing')
  changing() {
    return { layout: false, q: 'v' };
  }
}
