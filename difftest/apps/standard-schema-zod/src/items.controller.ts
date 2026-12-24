import { Body, Controller, Param, Post, Query, StandardSchemaValidationPipe, UsePipes, Get } from '@nestjs/common';
import { Id, Item, Many, Search } from './schemas.js';
import type { ItemDto } from './schemas.js';

// Controller level: a 422 instead of the 400.
@Controller('items')
@UsePipes(new StandardSchemaValidationPipe({ errorHttpStatusCode: 422 }))
export class ItemsController {
  @Post()
  create(@Body({ schema: Item }) item: ItemDto) {
    return item;
  }

  // Parameter level: messages cut after 40 characters (the controller's pipe runs first).
  @Post('many')
  many(@Body('list', { schema: Many }) list: unknown) {
    return { list };
  }

  @Get(':id')
  one(@Param('id', { schema: Id }) id: string, @Query({ schema: Search }) query: unknown) {
    return { id, query };
  }
}
