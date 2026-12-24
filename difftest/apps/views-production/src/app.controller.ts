import { Controller, Get, Render } from '@nestjs/common';

@Controller()
export class AppController {
  @Get()
  @Render('page')
  page() {
    return { title: 'cached' };
  }

  @Get('uncached')
  @Render('page')
  uncached() {
    return { title: 'not cached', cache: false };
  }

  @Get('late')
  @Render('late')
  late() {
    return { title: 'late' };
  }
}
