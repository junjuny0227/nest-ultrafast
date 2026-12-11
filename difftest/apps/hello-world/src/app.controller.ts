import { Controller, Get } from '@nestjs/common';

@Controller()
export class AppController {
  @Get()
  getHello(): string {
    return 'Hello World!';
  }

  @Get('info')
  getInfo() {
    return {
      name: 'nest-ultrafast',
      version: 1,
      ratio: 0.5,
      tags: ['rust', 'nest'],
      nested: { ok: true, nothing: null },
      10: 'integer keys come first in JavaScript',
    };
  }

  @Get('async')
  async getAsync(): Promise<string> {
    return 'async ok';
  }

  @Get('unicode')
  getUnicode() {
    return '안녕, Nest! 🦀 "quoted" <b>html</b>';
  }

  @Get('number')
  getNumber() {
    return 1e21;
  }

  @Get('boolean')
  getBoolean() {
    return false;
  }
}
