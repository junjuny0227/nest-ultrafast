import { Controller, Get, Param, SerializeOptions, UseInterceptors } from '@nestjs/common';
import { StandardSchemaSerializerInterceptor } from '@nestjs/common';
import { Out, Short } from './schemas.js';

const rows = [
  { id: 1, name: 'one', secret: 'x' },
  { id: 2, name: 'two', secret: 'y' },
];

@Controller('out')
@UseInterceptors(StandardSchemaSerializerInterceptor)
@SerializeOptions({ schema: Out })
export class OutController {
  @Get('one')
  one() {
    return rows[0];
  }

  @Get('list')
  list() {
    return rows;
  }

  // The handler's schema wins over the class's.
  @Get('short')
  @SerializeOptions({ schema: Short })
  short() {
    return rows;
  }

  @Get('bad')
  bad() {
    return { id: 'x', name: 3 };
  }

  @Get('bad-item')
  badItem() {
    return [rows[0], { id: 2 }, { name: 'z' }];
  }

  @Get('text')
  text() {
    return 'plain text';
  }

  @Get('null')
  nothing() {
    return null;
  }

  @Get('empty-list')
  empty() {
    return [];
  }

  @Get('nulls')
  nulls() {
    return [null, rows[1], 0];
  }

  @Get('async/:id')
  async later(@Param('id') id: string) {
    return { id: Number(id), name: id, extra: true };
  }
}
