import { Body, Controller, Get, HttpCode, HttpStatus, Param, ParseIntPipe, Post, Query, RequestMethod } from '@nestjs/common';
import { COUNTER, Color, DOUBLED, Flag, LEVELS, LIMITS, Level, Mixed, ORDERED, Odd, PREFIX, SAME } from './constants';
import { bump, clamp, describe, fib, label, positive, shout, TOP, twice } from './helpers';
import { ScopeService } from './scope.service';

const toDto = (name: string, n: number) => ({ name: `${PREFIX}-${name}`, n });

@Controller('scope')
export class ScopeController {
  constructor(private readonly service: ScopeService) {}

  @Get('tables')
  tables() {
    return { prefix: PREFIX, limits: LIMITS, levels: LEVELS, doubled: DOUBLED, ordered: ORDERED, top: TOP };
  }

  @Get('enums')
  enums() {
    return {
      color: Color,
      level: Level,
      mixed: Mixed,
      odd: Odd,
      red: Color.Red,
      mid: Level.Mid,
      name: Level[5],
      top: Level.Top,
      element: Level['High'],
      flag: Flag.On,
      keys: Object.assign({}, Level),
    };
  }

  @Get('status')
  @HttpCode(HttpStatus.ACCEPTED)
  status() {
    return { ok: HttpStatus.OK, teapot: HttpStatus.I_AM_A_TEAPOT, get: RequestMethod.GET, all: RequestMethod.ALL };
  }

  @Get('clamp/:n')
  clamp(@Param('n', ParseIntPipe) n: number) {
    return { value: clamp(n), dto: toDto('c', n) };
  }

  @Get('label')
  label(@Query('name') name: string, @Query('level') level?: string) {
    return { label: level === undefined ? label(name) : label(name, Number(level)) };
  }

  @Get('fib/:n')
  fib(@Param('n', ParseIntPipe) n: number) {
    return { value: fib(n) };
  }

  @Get('bump')
  bump() {
    const first = bump();
    return { first, second: bump(), hits: COUNTER.hits };
  }

  @Get('identity')
  identity() {
    return { same: SAME === LIMITS, levels: LEVELS === LEVELS };
  }

  @Post('describe')
  describe(@Body() body: { id: number; tags?: string[] }) {
    return { text: describe(body) };
  }

  @Get('positive/:n')
  positive(@Param('n', ParseIntPipe) n: number) {
    return { value: positive(n) };
  }

  @Get('async/:value')
  async shout(@Param('value') value: string) {
    return { once: await shout(value), twice: await twice(value) };
  }

  @Get('service')
  fromService() {
    return this.service.levels();
  }
}
