import { Body, Controller, Post } from '@nestjs/common';

// Standard library calls that stay a diagnostic (M12): each is located.
@Controller('cats')
export class CatsController {
  @Post('collate')
  collate(@Body() body: { a: string; b: string }) {
    return body.a.localeCompare(body.b);
  }

  @Post('normalize')
  normalize(@Body() body: { a: string }) {
    return body.a.normalize('NFC');
  }

  @Post('sine')
  sine(@Body() body: { x: number }) {
    return Math.sin(body.x);
  }

  @Post('replacer')
  replacer(@Body() body: { a: string }) {
    return body.a.replace('a', (m) => m);
  }

  @Post('fround')
  fround(@Body() body: { x: number }) {
    return Math.fround(body.x);
  }

  @Post('locale-upper')
  localeUpper(@Body() body: { a: string }) {
    return body.a.toLocaleUpperCase('tr');
  }

  @Post('union')
  union(@Body() body: { v: string | string[] }) {
    return body.v.includes('a');
  }

  @Post('array-text')
  arrayText(@Body() body: { list: number[] }) {
    return body.list.toString();
  }

  @Post('match')
  match(@Body() body: { a: string }) {
    return body.a.match('a');
  }

  @Post('locale-date')
  localeDate(@Body() body: { t: number }) {
    return new Date(body.t).toLocaleDateString('de-DE');
  }

  @Post('date-union')
  dateUnion(@Body() body: { d: Date & { zone: string } }) {
    return body.d.getTime();
  }

  @Post('map')
  map() {
    return new WeakMap();
  }

  @Post('each')
  each(@Body() body: { seen: Set<string>; out: string[] }) {
    body.seen.forEach(this.keep);
    return body.out;
  }

  private keep(value: string) {
    return value;
  }

  @Post('iterable')
  iterable(@Body() body: { items: Iterable<string> }) {
    return new Set(body.items).size;
  }

  @Post('dynamic')
  dynamic(@Body() body: any) {
    return body.cache.get('k');
  }

  @Post('reviver')
  reviver(@Body() body: { text: string }) {
    return JSON.parse(body.text, (k, v) => v);
  }

  @Post('compare')
  compare(@Body() body: { list: number[] }) {
    return body.list.sort(this.byValue);
  }

  private byValue(a: number, b: number) {
    return a - b;
  }

  @Post('keys')
  keys(@Body() body: { list: number[] }) {
    return body.list.keys();
  }
}
