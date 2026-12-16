import { Body, Controller, Get, Param, Post } from '@nestjs/common';
import { ItemDto } from './item.dto';

@Controller('code')
export class CodeController {
  @Get()
  hello() {
    return { app: 'bootstrap-code' };
  }

  @Get(':id')
  one(@Param('id') id: string) {
    return { id };
  }

  @Post('items')
  create(@Body() item: ItemDto) {
    return item;
  }
}

@Controller('health')
export class HealthController {
  @Get()
  health() {
    return 'ok';
  }
}
