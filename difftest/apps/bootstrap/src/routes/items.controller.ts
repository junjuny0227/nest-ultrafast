import { Controller, Delete, Get, Param } from '@nestjs/common';

/** `{ path: 'items/{*rest}', method: RequestMethod.DELETE }`: DELETE routes under `items`. */
@Controller('items')
export class ItemsController {
  @Get(':id')
  get(@Param('id') id: string) {
    return { id };
  }

  @Delete(':id')
  remove(@Param('id') id: string) {
    return { removed: id };
  }

  @Delete()
  clear() {
    return { cleared: true };
  }
}
