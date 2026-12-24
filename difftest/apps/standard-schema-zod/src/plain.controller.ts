import { Body, Controller, Get, HttpStatus, Post, StandardSchemaValidationPipe, UsePipes } from '@nestjs/common';
import { Item, Many, Ranked } from './schemas.js';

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
  // (`as object`: `maxErrorMessagesLength` is typed only since @nestjs/common 12.5.0, and
  // the app also builds at the floor, 12.0.0, where Nest ignores it.)
  @Post('cut')
  cut(@Body({ schema: Many, pipes: [new StandardSchemaValidationPipe({ maxErrorMessagesLength: 30, errorHttpStatusCode: HttpStatus.CONFLICT } as object)] }) list: unknown) {
    return list;
  }

  @Post('zero')
  zero(@Body({ schema: Item, pipes: [new StandardSchemaValidationPipe({ maxErrorMessagesLength: 0 } as object)] }) item: unknown) {
    return item;
  }

  @Post('all')
  all(@Body({ schema: Many, pipes: [new StandardSchemaValidationPipe({ maxErrorMessagesLength: Infinity } as object)] }) list: unknown) {
    return list;
  }

  // No pipe: the schema is not used.
  @Post('none')
  none(@Body({ schema: Item }) item: unknown) {
    return item;
  }

  @Post('ranked')
  @UsePipes(StandardSchemaValidationPipe)
  ranked(@Body({ schema: Ranked }) item: unknown) {
    return item;
  }

  // JSON of an object that contains itself: a 500, and the next request is answered.
  @Get('cycle')
  cycle() {
    const node: { id: number; children: unknown[]; self?: unknown } = { id: 1, children: [] };
    node.self = node;
    return node;
  }

  @Get('cycle/deep')
  deepCycle() {
    const node: { id: number; children: unknown[] } = { id: 1, children: [] };
    node.children.push({ parent: node });
    return [node];
  }
}
