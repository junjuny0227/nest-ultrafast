import { Body, Controller, Get, Post } from '@nestjs/common';

@Controller('cats')
export class CatsController {
  @Get('regex')
  regex() {
    return { pattern: /a+/ };
  }

  @Post('loose')
  loose(@Body() body: any) {
    return body.a == 1;
  }

  @Get('label')
  label() {
    outer: for (const a of [1, 2]) {
      for (const b of [3, 4]) {
        if (b > a) break outer;
      }
    }
    return 1;
  }

  @Post('in')
  forIn(@Body() body: any) {
    const keys: string[] = [];
    for (const key in body) keys.push(key);
    return keys;
  }

  @Post('call')
  optionalCall(@Body() body: { f?: () => number }) {
    return body.f?.();
  }

  @Post('nested')
  nested(@Body() body: any) {
    const { list: [first] } = body;
    return first;
  }

  @Post('map')
  map(@Body() body: { seen: Map<string, number>; out: number[] }) {
    for (const value of body.seen) body.out.push(value[1]);
    return 1;
  }

  @Post('tdz')
  tdz(@Body() body: any) {
    switch (body.kind) {
      case 1:
        const shared = 'one';
        return shared;
      default: {
        const read = () => shared;
        return read();
      }
    }
  }

  @Post('instance')
  instance(@Body() body: any) {
    return body instanceof WeakMap;
  }

  @Post('rest')
  rest(@Body() ...others: any[]) {
    return others;
  }

  @Post('empty')
  empty(@Body() {}: any) {
    return 1;
  }

  @Post('holes')
  holes() {
    return [1, , 2];
  }
}
