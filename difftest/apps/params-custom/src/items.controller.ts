import { Controller, Get, HttpStatus, Param, ParseBoolPipe, ParseFloatPipe, ParseIntPipe, ParseUUIDPipe, Query } from '@nestjs/common';

@Controller('items')
export class ItemsController {
  @Get('any/:id')
  any(@Param('id', new ParseUUIDPipe()) id: string) {
    return { id };
  }

  @Get('class/:id')
  byClass(@Param('id', ParseUUIDPipe) id: string) {
    return { id };
  }

  @Get('v4/:id')
  v4(@Param('id', new ParseUUIDPipe({ version: '4' })) id: string) {
    return { id };
  }

  @Get('v7/:id')
  v7(@Param('id', new ParseUUIDPipe({ version: 7 })) id: string) {
    return { id };
  }

  @Get('all/:id')
  all(@Param('id', new ParseUUIDPipe({ version: 'all' })) id: string) {
    return { id };
  }

  @Get('status/:id')
  status(@Param('id', new ParseUUIDPipe({ errorHttpStatusCode: HttpStatus.UNPROCESSABLE_ENTITY })) id: string) {
    return { id };
  }

  @Get('ref')
  ref(@Query('ref', ParseUUIDPipe) ref: string) {
    return { ref };
  }

  @Get('maybe')
  maybe(@Query('ref', new ParseUUIDPipe({ optional: true, version: '4' })) ref?: string) {
    return { ref: ref ?? 'none' };
  }

  @Get('page')
  page(@Query('page', new ParseIntPipe({ optional: true })) page?: number) {
    return { page: page ?? 1 };
  }

  @Get('count')
  count(@Query('n', new ParseIntPipe({ errorHttpStatusCode: HttpStatus.NOT_ACCEPTABLE })) n: number) {
    return { n };
  }

  @Get('flag')
  flag(@Query('on', new ParseBoolPipe({ errorHttpStatusCode: 418, optional: true })) on?: boolean) {
    return { on: on ?? 'unset' };
  }

  @Get('ratio')
  ratio(@Query('r', new ParseFloatPipe({ optional: false, errorHttpStatusCode: HttpStatus.BAD_GATEWAY })) r: number) {
    return { r };
  }
}
