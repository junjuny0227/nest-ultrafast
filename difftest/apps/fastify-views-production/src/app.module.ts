import { Controller, Get, Module, Render } from '@nestjs/common';

@Controller()
class PagesController {
  @Get()
  @Render('first')
  first() {
    return { title: 'x' };
  }

  @Get('ext')
  @Render('first.hbs')
  ext() {
    return { title: 'ext' };
  }

  @Get('late')
  @Render('late')
  late() {
    return { title: 'x' };
  }

  @Get('other/1')
  @Render('other/1')
  other1() {}

  @Get('other/2')
  @Render('other/2')
  other2() {}

  @Get('other/3')
  @Render('other/3')
  other3() {}

  @Get('other/4')
  @Render('other/4')
  other4() {}

  @Get('other/5')
  @Render('other/5')
  other5() {}

  @Get('other/6')
  @Render('other/6')
  other6() {}

  @Get('other/7')
  @Render('other/7')
  other7() {}

  @Get('other/8')
  @Render('other/8')
  other8() {}

  @Get('other/9')
  @Render('other/9')
  other9() {}

  @Get('other/10')
  @Render('other/10')
  other10() {}

  @Get('other/11')
  @Render('other/11')
  other11() {}

  @Get('other/12')
  @Render('other/12')
  other12() {}

  @Get('other/13')
  @Render('other/13')
  other13() {}

  @Get('other/14')
  @Render('other/14')
  other14() {}

  @Get('other/15')
  @Render('other/15')
  other15() {}

  @Get('other/16')
  @Render('other/16')
  other16() {}

  @Get('other/17')
  @Render('other/17')
  other17() {}

  @Get('other/18')
  @Render('other/18')
  other18() {}

  @Get('other/19')
  @Render('other/19')
  other19() {}

  @Get('other/20')
  @Render('other/20')
  other20() {}

  @Get('other/21')
  @Render('other/21')
  other21() {}

  @Get('other/22')
  @Render('other/22')
  other22() {}

  @Get('other/23')
  @Render('other/23')
  other23() {}

  @Get('other/24')
  @Render('other/24')
  other24() {}

  @Get('other/25')
  @Render('other/25')
  other25() {}

  @Get('other/26')
  @Render('other/26')
  other26() {}

  @Get('other/27')
  @Render('other/27')
  other27() {}

  @Get('other/28')
  @Render('other/28')
  other28() {}

  @Get('other/29')
  @Render('other/29')
  other29() {}

  @Get('other/30')
  @Render('other/30')
  other30() {}

  @Get('other/31')
  @Render('other/31')
  other31() {}

  @Get('other/32')
  @Render('other/32')
  other32() {}

  @Get('other/33')
  @Render('other/33')
  other33() {}

  @Get('other/34')
  @Render('other/34')
  other34() {}

  @Get('other/35')
  @Render('other/35')
  other35() {}

  @Get('other/36')
  @Render('other/36')
  other36() {}

  @Get('other/37')
  @Render('other/37')
  other37() {}

  @Get('other/38')
  @Render('other/38')
  other38() {}

  @Get('other/39')
  @Render('other/39')
  other39() {}

  @Get('other/40')
  @Render('other/40')
  other40() {}

  @Get('other/41')
  @Render('other/41')
  other41() {}

  @Get('other/42')
  @Render('other/42')
  other42() {}

  @Get('other/43')
  @Render('other/43')
  other43() {}

  @Get('other/44')
  @Render('other/44')
  other44() {}

  @Get('other/45')
  @Render('other/45')
  other45() {}

  @Get('other/46')
  @Render('other/46')
  other46() {}

  @Get('other/47')
  @Render('other/47')
  other47() {}

  @Get('other/48')
  @Render('other/48')
  other48() {}

  @Get('other/49')
  @Render('other/49')
  other49() {}

  @Get('other/50')
  @Render('other/50')
  other50() {}
}

@Module({ controllers: [PagesController] })
export class AppModule {}
