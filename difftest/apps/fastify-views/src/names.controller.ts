import { Controller, Get, Render } from '@nestjs/common';

/** How a view's name finds its file. */
@Controller()
export class NamesController {
  @Get('name/index')
  @Render('index')
  name0() {
    return { title: 'T' };
  }

  @Get('name/index-ext')
  @Render('index.hbs')
  name1() {
    return { title: 'T' };
  }

  @Get('name/html')
  @Render('page.html')
  name2() {
    return { title: 'T' };
  }

  @Get('name/dot')
  @Render('a.b')
  name3() {
    return { title: 'T' };
  }

  @Get('name/html-no-ext')
  @Render('page')
  name4() {
    return { title: 'T' };
  }

  @Get('name/folder')
  @Render('folder')
  name5() {
    return { title: 'T' };
  }

  @Get('name/sub')
  @Render('sub/page')
  name6() {
    return { title: 'T' };
  }

  @Get('name/sub-dot')
  @Render('./sub/page.hbs')
  name7() {
    return { title: 'T' };
  }

  @Get('name/sub-up')
  @Render('sub/../index')
  name8() {
    return { title: 'T' };
  }

  @Get('name/sub-abs')
  @Render('/sub/page.hbs')
  name9() {
    return { title: 'T' };
  }

  @Get('name/outside')
  @Render('../outside.hbs')
  name10() {
    return { title: 'T' };
  }

  @Get('name/outside-dir')
  @Render('../public-looking/view')
  name11() {
    return { title: 'T' };
  }

  @Get('name/trailing')
  @Render('sub/')
  name12() {
    return { title: 'T' };
  }

  @Get('name/directory')
  @Render('dir.hbs')
  name13() {
    return { title: 'T' };
  }

  @Get('name/missing')
  @Render('missing')
  name14() {
    return { title: 'T' };
  }

  @Get('name/missing-dir')
  @Render('nope/missing')
  name15() {
    return { title: 'T' };
  }

  @Get('name/empty')
  @Render('empty')
  name16() {
    return { title: 'T' };
  }

  @Get('name/bom')
  @Render('bom')
  name17() {
    return { title: 'T' };
  }

  @Get('name/invalid')
  @Render('invalid')
  name18() {
    return { title: 'T' };
  }

  @Get('name/hangul')
  @Render('한글')
  name19() {
    return { title: 'T' };
  }

  @Get('name/case')
  @Render('INDEX')
  name20() {
    return { title: 'T' };
  }
}
