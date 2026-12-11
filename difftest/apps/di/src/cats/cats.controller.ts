import { Body, Controller, Delete, Get, HttpCode, OnModuleInit, Param, ParseIntPipe, Patch, Post, Query } from '@nestjs/common';
import { LoggerService } from '../core/logger.service';
import { CatsService } from './cats.service';

@Controller('cats')
export class CatsController implements OnModuleInit {
  private requests = 0;

  constructor(
    private readonly cats: CatsService,
    private readonly logger: LoggerService,
  ) {}

  onModuleInit() {
    this.logger.log('cats controller ready');
  }

  @Get()
  findAll(@Query('olderThan') olderThan?: string) {
    this.requests++;
    if (olderThan !== undefined) {
      return this.cats.olderThan(Number(olderThan));
    }
    return this.cats.findAll();
  }

  @Get('names')
  async names() {
    return await this.cats.findAllAsync();
  }

  @Get('names-promise')
  namesPromise() {
    return this.cats.findAllAsync();
  }

  @Get('count')
  count() {
    return { count: this.cats.count(), requests: this.requests };
  }

  @Get('index')
  index(@Query('name') name: string) {
    return { index: this.cats.indexOf(name) };
  }

  @Get('broken')
  broken() {
    const missing = this.cats.findAll()[99];
    return missing.name;
  }

  @Get(':id')
  findOne(@Param('id', ParseIntPipe) id: number) {
    return this.cats.findOne(id);
  }

  @Get(':id/describe')
  describe(@Param('id', ParseIntPipe) id: number) {
    return this.cats.describe(id);
  }

  @Post()
  create(@Body() body: { name?: unknown; age?: unknown; breed?: unknown }) {
    return this.cats.create(body);
  }

  @Post(':id/tags')
  @HttpCode(200)
  tag(@Param('id', ParseIntPipe) id: number, @Body('tag') tag: string) {
    return this.cats.tag(id, tag);
  }

  @Patch(':id')
  update(@Param('id', ParseIntPipe) id: number, @Body() changes: { name?: string; age?: number }) {
    return this.cats.update(id, changes);
  }

  @Delete(':id')
  @HttpCode(204)
  remove(@Param('id', ParseIntPipe) id: number) {
    this.cats.remove(id);
  }
}
