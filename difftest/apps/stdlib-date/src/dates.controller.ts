import { Body, ClassSerializerInterceptor, Controller, Get, Post, Query, UseInterceptors } from '@nestjs/common';

interface Parts {
  y: any;
  m: any;
  d?: any;
  h?: any;
  mi?: any;
  s?: any;
  ms?: any;
  n: number;
}

class Event {
  name: string;
  when: Date;

  constructor(name: string, when: Date) {
    this.name = name;
    this.when = when;
  }
}

@Controller('dates')
export class DatesController {
  /** Every getter and format of the date `new Date(v)` makes. */
  private describe(date: Date) {
    let iso: string;
    try {
      iso = date.toISOString();
    } catch (e) {
      iso = e instanceof RangeError ? `RangeError: ${e.message}` : 'other';
    }
    return {
      time: String(date.getTime()),
      valueOf: String(date.valueOf()),
      iso,
      json: date.toJSON(),
      utc: date.toUTCString(),
      string: date.toString(),
      dateString: date.toDateString(),
      timeString: date.toTimeString(),
      offset: String(date.getTimezoneOffset()),
      utcParts: [date.getUTCFullYear(), date.getUTCMonth(), date.getUTCDate(), date.getUTCDay(), date.getUTCHours(), date.getUTCMinutes(), date.getUTCSeconds(), date.getUTCMilliseconds()].map((x) => String(x)),
      localParts: [date.getFullYear(), date.getMonth(), date.getDate(), date.getDay(), date.getHours(), date.getMinutes(), date.getSeconds(), date.getMilliseconds()].map((x) => String(x)),
    };
  }

  @Post('from')
  from(@Body() body: { v: any }) {
    return this.describe(new Date(body.v));
  }

  @Post('parse')
  parse(@Body() body: { s: string }) {
    const parsed = Date.parse(body.s);
    const date = new Date(body.s);
    return { parsed: String(parsed), same: String(parsed) === String(date.getTime()), json: JSON.stringify({ date }) };
  }

  @Post('parts')
  parts(@Body() b: Parts) {
    let date: Date;
    let utc: number;
    if (b.n === 2) {
      date = new Date(b.y, b.m);
      utc = Date.UTC(b.y, b.m);
    } else if (b.n === 3) {
      date = new Date(b.y, b.m, b.d);
      utc = Date.UTC(b.y, b.m, b.d);
    } else if (b.n === 4) {
      date = new Date(b.y, b.m, b.d, b.h);
      utc = Date.UTC(b.y, b.m, b.d, b.h);
    } else if (b.n === 5) {
      date = new Date(b.y, b.m, b.d, b.h, b.mi);
      utc = Date.UTC(b.y, b.m, b.d, b.h, b.mi);
    } else if (b.n === 6) {
      date = new Date(b.y, b.m, b.d, b.h, b.mi, b.s);
      utc = Date.UTC(b.y, b.m, b.d, b.h, b.mi, b.s);
    } else {
      date = new Date(b.y, b.m, b.d, b.h, b.mi, b.s, b.ms);
      utc = Date.UTC(b.y, b.m, b.d, b.h, b.mi, b.s, b.ms);
    }
    return { local: String(date.getTime()), utc: String(utc), iso: date.toJSON(), yearOnly: String(Date.UTC(b.y)) };
  }

  @Post('copy')
  copy(@Body() body: { t: number }) {
    const first = new Date(body.t);
    const second = new Date(first);
    second.setUTCFullYear(2000);
    return { first: first.toJSON(), second: second.toJSON(), distinct: first !== second, same: new Date(first.getTime()).getTime() === first.getTime() };
  }

  @Post('arith')
  arith(@Body() body: { a: number; b: number }) {
    const a = new Date(body.a);
    const b = new Date(body.b);
    return {
      minus: String(+a - +b),
      difference: String(a.getTime() - b.getTime()),
      less: a < b,
      lessEqual: a <= b,
      greater: a > b,
      greaterEqual: a >= b,
      equal: a.getTime() === b.getTime(),
      unaryPlus: String(+a),
      plusText: a + "!",
      template: `${a} / ${b}`,
      string: String(b),
      number: String(Number(a)),
      isNaN: isNaN(+a),
      typeOf: typeof a,
      instance: a instanceof Date,
      notInstance: (body.a as unknown) instanceof Date,
      halfDayLater: new Date(a.getTime() + 12 * 60 * 60 * 1000).toJSON(),
    };
  }

  @Post('json')
  json(@Body() body: { t: number; u: number }) {
    const event = new Event('launch', new Date(body.t));
    return {
      event,
      list: [new Date(body.t), new Date(body.u), null],
      nested: { when: { at: new Date(body.u) } },
      text: JSON.stringify(new Date(body.u)),
    };
  }

  @Post('serialized')
  @UseInterceptors(ClassSerializerInterceptor)
  serialized(@Body() body: { t: number }) {
    return { event: new Event('serialized', new Date(body.t)), at: new Date(body.t), list: [new Date(body.t)] };
  }

  @Get('raw')
  raw(@Query('t') t: string) {
    return new Date(Number(t));
  }

  @Get('now')
  now() {
    const before = Date.now();
    const date = new Date();
    const bare = new Date;
    const after = Date.now();
    return {
      typeOf: typeof date,
      instance: date instanceof Date && bare instanceof Date,
      inRange: before <= date.getTime() && date.getTime() <= after + 1,
      integral: Number.isInteger(date.getTime()),
      isoShape: date.toISOString().length === 24 && date.toISOString().endsWith('Z'),
      daysSinceEpochPositive: Math.floor(date.getTime() / 86400000) > 20000,
    };
  }

  @Get('log')
  log() {
    const date = new Date(0);
    console.log(date, { date, list: [new Date(-1)] }, new Date(Number.NaN));
    console.log('%s and %s', date, new Date(8.64e15));
    return 'logged';
  }

  @Post('dynamic')
  dynamic(@Body() body: { v: any; kind: string }) {
    const value: any = body.kind === 'date' ? new Date(body.v) : body.v;
    return { time: String(value.getTime()), iso: value.toJSON() };
  }
}
