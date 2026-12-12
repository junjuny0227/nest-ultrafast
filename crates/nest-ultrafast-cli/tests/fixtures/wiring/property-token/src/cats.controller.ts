import { Controller, Get, Inject } from '@nestjs/common';

@Controller('cats')
export class CatsController {
  @Inject('PREFIX')
  private readonly prefix!: string;

  @Get()
  findAll() {
    return `${this.prefix}cats`;
  }
}
