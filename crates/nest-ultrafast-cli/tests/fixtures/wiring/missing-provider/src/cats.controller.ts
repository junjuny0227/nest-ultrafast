import { Controller, Get } from '@nestjs/common';
import { CatsService } from './cats.service';
import { LoggerService } from './logger.service';

@Controller('cats')
export class CatsController {
  constructor(
    private readonly logger: LoggerService,
    private readonly cats: CatsService,
  ) {}

  @Get()
  findAll() {
    return this.cats.findAll();
  }
}
