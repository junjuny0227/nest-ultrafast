import { Body, Controller, Get, Param, Post, Query, ValidationPipe } from '@nestjs/common';
import type { CreateDto as TypeOnlyDto, Id } from './dto';
import { CreateDto, Plain, Schema, Status } from './dto';

/** What `ValidationPipe` makes of the types. */
@Controller('validated')
export class ValidatedController {
  @Get('status')
  status(@Query('status', new ValidationPipe({ transform: true })) status: Status) {
    return { status, type: typeof status };
  }

  @Get('id/:id')
  id(@Param('id', new ValidationPipe({ transform: true })) id: Id) {
    return { id, type: typeof id };
  }

  @Get('number/:id')
  number(@Param('id', new ValidationPipe({ transform: true })) id: number) {
    return { id, type: typeof id };
  }

  @Get('schema')
  schema(@Query('q', new ValidationPipe({ whitelist: true })) q: Schema) {
    return { q };
  }

  @Post('dto')
  dto(@Body(new ValidationPipe({ transform: true })) dto: CreateDto) {
    return Object.keys(dto);
  }

  @Post('type-only')
  typeOnly(@Body(new ValidationPipe({ transform: true })) dto: TypeOnlyDto) {
    return { type: typeof dto, age: dto.age };
  }

  @Get('fields')
  fields() {
    return Object.keys(new Plain());
  }
}
