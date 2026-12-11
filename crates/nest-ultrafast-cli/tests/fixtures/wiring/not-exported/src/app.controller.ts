import { Controller, Get } from '@nestjs/common';
import { CatsService } from './cats.service';

@Controller()
export class AppController {
  constructor(private readonly cats: CatsService) {}

  @Get()
  findAll() {
    return this.cats.findAll();
  }
}
