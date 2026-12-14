import { Body, Controller, Get, Header, NotFoundException, Post } from '@nestjs/common';

@Controller('items')
export class ItemsController {
  @Get()
  list() {
    return [{ id: 1, name: 'first' }];
  }

  @Get('vary')
  @Header('Vary', 'Accept')
  vary() {
    return 'varies by Accept';
  }

  @Get('total')
  @Header('X-Total', '3')
  total() {
    return { total: 3 };
  }

  @Post()
  create(@Body() body: unknown) {
    return { created: body };
  }

  @Get('missing')
  missing() {
    throw new NotFoundException('no such item');
  }
}
