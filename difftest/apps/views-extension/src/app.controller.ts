import { Body, Controller, Get, Post, Render } from '@nestjs/common';

@Controller()
export class AppController {
  @Get()
  @Render('page.hbs')
  page() {
    return { value: '<1>' };
  }

  @Post()
  @Render('page.hbs')
  posted(@Body('value') value: unknown) {
    return { value };
  }

  @Post('raw')
  @Render('raw.hbs')
  raw(@Body('value') value: unknown) {
    return { value };
  }

  @Post('text')
  text(@Body() body: { value: string }) {
    return { text: `${body.value}` };
  }

  @Get('missing')
  @Render('missing.hbs')
  missing() {
    return {};
  }
}
