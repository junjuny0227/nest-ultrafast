import { BadRequestException, Body, Controller, Get, Param, Post, Query } from '@nestjs/common';

@Controller('logic')
export class LogicController {
  @Get('compare')
  compare(@Query('a') a: string, @Query('b') b: string) {
    if (a === undefined || b === undefined) {
      throw new BadRequestException('a and b are required');
    }
    if (a === b) {
      return 'same';
    } else if (a !== b && a.length === b.length) {
      return 'same length';
    }
    return `different: ${a} vs ${b}`;
  }

  @Get('plus')
  plus(@Query('a') a: string, @Query() q: Record<string, unknown>) {
    const label = 'sum';
    return { label, concat: a + 1, listPlus: q.b + '!', list: [a, q.b, undefined, null] };
  }

  // The query object has no prototype, so turning it into a string throws a TypeError.
  @Get('proto/:id')
  proto(@Query() q: Record<string, unknown>, @Param() params: Record<string, string>, @Query('which') which: string) {
    if (which === 'params') {
      return `params: ${params}`;
    }
    return 'query: ' + q;
  }

  @Post('values')
  values(@Body() body: any) {
    return {
      text: `${body.n}|${body.list}|${body.obj}|${body.missing}|${body.nil}`,
      n: body.n,
      same: body.n === body.m,
      length: body.s.length,
      nested: body.obj.inner,
      fallback: body.missing ?? 'default',
      either: body.zero || 'falsy',
      both: body.s && body.n,
      not: !body.s,
      pick: body.n === 1 ? 'one' : 'other',
      negative: -body.n,
    };
  }

  @Post('stringify')
  stringify(@Body() body: unknown) {
    return JSON.stringify(body);
  }
}
