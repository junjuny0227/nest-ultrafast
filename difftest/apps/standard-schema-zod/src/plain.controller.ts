import { Body, Controller, HttpStatus, Post, StandardSchemaValidationPipe, UsePipes } from '@nestjs/common';
import { Item, Many } from './schemas.js';

@Controller('plain')
export class PlainController {
  // Handler level, the class: Nest creates it with the defaults.
  @Post()
  @UsePipes(StandardSchemaValidationPipe)
  create(@Body({ schema: Item }) item: unknown) {
    return item;
  }

  // transform: false hands the handler the value as it came (unknown keys kept).
  @Post('raw')
  @UsePipes(new StandardSchemaValidationPipe({ transform: false }))
  raw(@Body({ schema: Item }) item: unknown) {
    return item;
  }

  // Parameter-level pipes: messages cut after 30 characters, the status 409.
  @Post('cut')
  cut(@Body({ schema: Many, pipes: [new StandardSchemaValidationPipe({ maxErrorMessagesLength: 30, errorHttpStatusCode: HttpStatus.CONFLICT })] }) list: unknown) {
    return list;
  }

  @Post('zero')
  zero(@Body({ schema: Item, pipes: [new StandardSchemaValidationPipe({ maxErrorMessagesLength: 0 })] }) item: unknown) {
    return item;
  }

  @Post('all')
  all(@Body({ schema: Many, pipes: [new StandardSchemaValidationPipe({ maxErrorMessagesLength: Infinity })] }) list: unknown) {
    return list;
  }

  // No pipe: the schema is not used.
  @Post('none')
  none(@Body({ schema: Item }) item: unknown) {
    return item;
  }
}
