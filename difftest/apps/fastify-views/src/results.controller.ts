import { Controller, Get, Render } from '@nestjs/common';

class Item {
  title = 'own';
  get upper() {
    return this.title.toUpperCase();
  }
}

/** What a handler returns becomes the view's data. */
@Controller('results')
export class ResultsController {
  @Get('object')
  @Render('data')
  r0(): any {
    return { title: 'x', layout: 'other', settings: { views: 'v' }, _locals: { title: 'l' }, cache: true };
  }

  @Get('instance')
  @Render('data')
  r1(): any {
    return new Item();
  }

  @Get('undefined')
  @Render('data')
  r2(): any {
    return undefined;
  }

  @Get('null')
  @Render('data')
  r3(): any {
    return null;
  }

  @Get('number')
  @Render('data')
  r4(): any {
    return 7;
  }

  @Get('boolean')
  @Render('data')
  r5(): any {
    return true;
  }

  @Get('string')
  @Render('indexed')
  r6(): any {
    return 'héllo';
  }

  @Get('empty-string')
  @Render('indexed')
  r7(): any {
    return '';
  }

  @Get('array')
  @Render('indexed')
  r8(): any {
    return ['a', { b: 1 }];
  }

  @Get('map')
  @Render('data')
  r9(): any {
    return new Map([['title', 'x']]);
  }

  @Get('set')
  @Render('data')
  r10(): any {
    return new Set(['title']);
  }

  @Get('date')
  @Render('data')
  r11(): any {
    return new Date(0);
  }

  @Get('promise')
  @Render('data')
  r12(): any {
    return Promise.resolve({ title: 'p' });
  }

  @Get('nested')
  @Render('proto')
  nested() {
    return { item: new Item(), text: ' text ', list: ['a', 'b'], n: 5, map: new Map([['k', 'v']]), plain: { a: 1 }, yes: true, nothing: null };
  }

  @Get('twice')
  @Render('proto')
  async twice() {
    return { item: new Item(), text: 'x', list: [], n: 0 };
  }
}
