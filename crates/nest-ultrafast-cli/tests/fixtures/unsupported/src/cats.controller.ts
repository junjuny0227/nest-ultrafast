import { Controller, Get, HttpCode, Param } from '@nestjs/common';
import { CatsService } from './cats.service';

@Controller('cats')
export class CatsController {
  constructor(private readonly cats: CatsService) {}

  @Get()
  findAll() {
    return this.cats.findAll();
  }

  @Get(':id')
  findOne(@Param('id') id: string) {
    return id;
  }

  @Get('greeting')
  @HttpCode(202)
  greet() {
    return `hello ${'world'}`;
  }
}
