import { Body, Controller, Get, Post, Query } from '@nestjs/common';
import { SyntaxService } from './syntax.service';

@Controller('loops')
export class LoopsController {
  constructor(private readonly syntax: SyntaxService) {}

  @Get('for')
  forLoop(@Query('n') n: string) {
    const limit = Number(n);
    const odd: number[] = [];
    let total = 0;
    for (let i = 0; i < 100; i++) {
      if (i % 2 === 0) continue;
      if (i > limit) break;
      odd.push(i);
      total += i;
    }
    let countdown = '';
    let k = limit;
    while (k > 0) {
      countdown += `${k}`;
      k -= 2;
    }
    let runs = 0;
    do {
      runs++;
    } while (runs < limit && runs < 3);
    let spins = 0;
    for (;;) {
      spins++;
      if (spins >= 4) break;
    }
    return { odd, total, countdown, runs, spins };
  }

  @Post('of')
  async forOf(@Body() body: { nums: number[]; pairs: [string, number][]; text: string }) {
    const doubled: number[] = [];
    for (const value of body.nums) {
      if (value < 0) continue;
      if (value > 100) break;
      doubled.push(await this.syntax.double(value));
    }
    const named: string[] = [];
    for (const [key, count = 0] of body.pairs) named.push(`${key}=${count}`);
    const points: string[] = [];
    for (const point of body.text) points.push(point);
    // The array is read live: elements pushed during the loop are visited.
    const grown = [1, 2];
    for (const value of grown) {
      if (grown.length < 5) grown.push(value * 10);
    }
    const nested: string[] = [];
    for (const a of [1, 2, 3]) {
      for (const b of [1, 2, 3]) {
        if (b > a) break;
        if (b === 2) continue;
        nested.push(`${a}${b}`);
      }
    }
    return { doubled, named, points, grown, nested, firstOver: this.syntax.firstOver(body.nums, 10) };
  }

  @Post('of-nothing')
  ofNothing(@Body() body: { nums: number[] }) {
    let count = 0;
    for (const value of body.nums) count += value;
    return { count };
  }

  @Get('switch')
  switchCase(@Query('v') v: string) {
    const seen: string[] = [];
    const n = Number(v);
    switch (v) {
      case 'a':
        seen.push('a');
      case 'b':
        seen.push('b');
        break;
      default:
        seen.push('default');
      case 'c': {
        seen.push('c');
        const after = `after ${v}`;
        seen.push(after);
      }
      case '1':
        seen.push('one as a string');
    }
    switch (n) {
      case 1:
        seen.push('one as a number');
        break;
      case NaN:
        seen.push('never: NaN !== NaN');
    }
    const kinds: string[] = [];
    for (const item of [0, 1, 2, 3]) {
      switch (item % 3) {
        case 0:
          continue;
        case 1:
          kinds.push(`odd ${item}`);
          break;
        default:
          kinds.push(`other ${item}`);
      }
      kinds.push(`end ${item}`);
    }
    return { seen, kinds };
  }

  @Get('async-switch')
  async asyncSwitch(@Query('v') v: string) {
    let out = 0;
    switch (await this.syntax.double(Number(v))) {
      case 2:
        out = await this.syntax.double(100);
        break;
      case 4:
        return { early: true };
      default:
        out = -1;
    }
    return { out };
  }
}
