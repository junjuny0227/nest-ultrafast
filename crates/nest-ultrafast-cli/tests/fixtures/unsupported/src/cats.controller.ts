import { Controller, Get, HttpCode, Param, Query, Redirect, Req, ParseArrayPipe } from '@nestjs/common';
import { CatsService } from './cats.service';

@Controller('cats')
export class CatsController {
  constructor(private readonly cats: CatsService) {}

  @Get()
  findAll() {
    return this.cats;
  }

  @Get('*rest')
  findOne(@Param('id', ParseArrayPipe) id: string) {
    return id;
  }

  @Get('greeting')
  @Redirect('/')
  greet(@Req() req: unknown) {
    return 'hello';
  }

  @Get('double')
  @HttpCode(42)
  double(@Query('n') n: string) {
    return n.length ** 2;
  }
  static count = 0;
}
