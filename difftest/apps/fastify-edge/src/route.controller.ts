import { Controller, Get, Param, ParseIntPipe, Post } from '@nestjs/common';

/** find-my-way's matching. */
@Controller('route')
export class RouteController {
  @Get()
  root() {
    return 'root';
  }

  @Get('items/:id')
  item(@Param('id') id: string) {
    return { item: id };
  }

  @Get('items/top')
  top() {
    return 'top';
  }

  @Get('items/:id/parts/:part')
  part(@Param() params: any) {
    return params;
  }

  @Get('items/:id/parts/all')
  parts(@Param() params: any) {
    return { all: params };
  }

  @Get('number/:n')
  number(@Param('n', ParseIntPipe) n: number) {
    return { n };
  }

  @Get('Case/Sensitive')
  sensitive() {
    return 'case';
  }

  @Post('items/:id')
  save(@Param('id') id: string) {
    return { saved: id };
  }

  @Get('items/topic')
  topic() {
    return 'topic';
  }
}
