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
}
