import { Controller, Get, ParseBoolPipe, ParseFloatPipe, ParseIntPipe, Query } from '@nestjs/common';

@Controller('query')
export class QueryController {
  @Get()
  all(@Query() query: Record<string, unknown>) {
    return query;
  }

  @Get('hello')
  hello(@Query('name') name: string) {
    return `Hello, ${name}!`;
  }

  @Get('page')
  page(@Query('page', ParseIntPipe) page: number, @Query('size', ParseIntPipe) size: number) {
    return { page, size, offset: page + size };
  }

  @Get('ratio')
  ratio(@Query('r', ParseFloatPipe) r: number) {
    return String(r);
  }

  @Get('flag')
  flag(@Query('on', ParseBoolPipe) on: boolean) {
    if (on) {
      return 'enabled';
    } else {
      return 'disabled';
    }
  }

  @Get('json')
  json(@Query() query: Record<string, unknown>) {
    return JSON.stringify(query);
  }
}
