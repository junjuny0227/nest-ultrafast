import { Controller, Get, Param, ParseUUIDPipe } from '@nestjs/common';

@Controller('items')
export class ItemsController {
  @Get('v7/:id')
  v7(@Param('id', new ParseUUIDPipe({ version: 7 })) id: string) {
    return { id };
  }

  @Get('all/:id')
  all(@Param('id', new ParseUUIDPipe({ version: 'all' })) id: string) {
    return { id };
  }
}
