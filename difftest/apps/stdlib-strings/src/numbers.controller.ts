import { Body, Controller, Post } from '@nestjs/common';

interface NumberInput {
  x: number;
  d?: any;
}

@Controller('numbers')
export class NumbersController {
  @Post('fixed')
  fixed(@Body() body: NumberInput) {
    return { fixed: body.x.toFixed(body.d), zero: body.x.toFixed(), two: body.x.toFixed(2) };
  }

  @Post('precision')
  precision(@Body() body: NumberInput) {
    return { precision: body.x.toPrecision(body.d), none: body.x.toPrecision() };
  }

  @Post('radix')
  radix(@Body() body: NumberInput) {
    return { radix: body.x.toString(body.d), ten: body.x.toString(), valueOf: body.x.valueOf() };
  }

  @Post('special')
  special(@Body() body: { s: string; d: number }) {
    // NaN and Infinity cannot travel in JSON: made from strings.
    const x = Number(body.s);
    return { fixed: x.toFixed(body.d), precision: x.toPrecision(body.d + 1), radix: x.toString(body.d + 2), text: String(x) };
  }

  @Post('statics')
  statics(@Body() body: { v: any }) {
    const v = body.v;
    return {
      isFinite: Number.isFinite(v),
      isNaN: Number.isNaN(v),
      isInteger: Number.isInteger(v),
      isSafeInteger: Number.isSafeInteger(v),
      globalIsFinite: isFinite(v),
      parseFloat: String(parseFloat(v)),
      numberParseFloat: String(Number.parseFloat(v)),
      parseInt: String(Number.parseInt(v)),
      parseInt10: String(Number.parseInt(v, 10)),
      boolean: Boolean(v),
      isArray: Array.isArray(v),
    };
  }

  @Post('math')
  math(@Body() body: { a: any; b: any; c: any }) {
    const { a, b, c } = body;
    return {
      max: this.show(Math.max(a, b, c)),
      min: this.show(Math.min(a, b, c)),
      maxTwo: this.show(Math.max(a, b)),
      minOne: this.show(Math.min(a)),
      empty: [String(Math.max()), String(Math.min())],
      floor: this.show(Math.floor(a)),
      ceil: this.show(Math.ceil(a)),
      round: this.show(Math.round(a)),
      abs: this.show(Math.abs(a)),
      trunc: this.show(Math.trunc(a)),
      sign: this.show(Math.sign(a)),
      sqrt: this.show(Math.sqrt(a)),
    };
  }

  /** A number as text, `-0` as `-Infinity` (`1 / -0`): JSON writes both zeros as `0`. */
  private show(n: number) {
    return n === 0 ? String(1 / n) : String(n);
  }

  @Post('rounding')
  rounding(@Body() body: { values: number[] }) {
    return body.values.map((v) => [String(Math.round(v)), v.toFixed(1), v.toFixed(0), v.toPrecision(2)]);
  }

  @Post('constants')
  constants() {
    return {
      math: [Math.PI, Math.E, Math.LN2, Math.LN10, Math.LOG2E, Math.LOG10E, Math.SQRT2, Math.SQRT1_2],
      number: [Number.MAX_SAFE_INTEGER, Number.MIN_SAFE_INTEGER, Number.EPSILON, Number.MAX_VALUE, Number.MIN_VALUE],
      special: [String(Number.NaN), String(Number.POSITIVE_INFINITY), String(Number.NEGATIVE_INFINITY)],
      area: Math.round(Math.PI * 100) / 100,
    };
  }

  @Post('random')
  random() {
    const r = Math.random();
    const id = Math.random().toString(36).substr(2, 9);
    return { inRange: r >= 0 && r < 1, type: typeof r, idChars: id.split('').filter((ch) => '0123456789abcdefghijklmnopqrstuvwxyz'.includes(ch)).length === id.length };
  }
}
