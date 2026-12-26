import {
  Body,
  CallHandler,
  Controller,
  ExecutionContext,
  Get,
  Header,
  HttpCode,
  Injectable,
  NestInterceptor,
  NotFoundException,
  Param,
  Post,
  Query,
  Render,
  UseInterceptors,
} from '@nestjs/common';
import { Observable, map } from 'rxjs';

@Injectable()
class WrapInterceptor implements NestInterceptor {
  intercept(_context: ExecutionContext, next: CallHandler): Observable<unknown> {
    return next.handle().pipe(map((data) => ({ title: `wrapped ${data.title}` })));
  }
}

/** The status and the headers of a page. */
@Controller('replies')
export class RepliesController {
  @Get('headers')
  @Header('X-One', '1')
  @Header('Cache-Control', 'no-store')
  @Render('index')
  headers() {
    return { title: 'headers' };
  }

  @Post('created')
  @Render('index')
  created(@Body() body: { title: string }) {
    return body;
  }

  @Get('teapot')
  @HttpCode(418)
  @Render('index')
  teapot() {
    return { title: 'teapot' };
  }

  @Get('s204')
  @HttpCode(204)
  @Header('X-One', '1')
  @Render('index')
  s204() {
    return { title: '204' };
  }

  @Get('s205')
  @HttpCode(205)
  @Header('X-One', '1')
  @Render('index')
  s205() {
    return { title: '205' };
  }

  @Get('s304')
  @HttpCode(304)
  @Header('X-One', '1')
  @Render('index')
  s304() {
    return { title: '304' };
  }

  @Get('missing')
  @Header('X-One', '1')
  @Render('missing')
  missing() {
    return {};
  }

  @Get('throws')
  @Render('index')
  throws() {
    throw new NotFoundException('no such page');
  }

  @Get('wrapped')
  @UseInterceptors(WrapInterceptor)
  @Render('index')
  wrapped() {
    return { title: 'x' };
  }

  @Get('changing')
  @Render('changing')
  changing(@Query('title') title: string) {
    return { title };
  }

  @Get('blocks/:id')
  @Render('blocks')
  blocks(@Param('id') id: string) {
    return {
      id,
      yes: true,
      no: false,
      zero: 0,
      none: [],
      list: [{ name: 'a', tags: ['x', 'y'] }, { name: '<b>', tags: [] }],
      object: { one: 1, two: { name: 'n' } },
      html: `<i>&"'\`=</i>`,
      text: '한글 🦊',
    };
  }
}
