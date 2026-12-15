import { Controller, Get, Param, Query } from '@nestjs/common';
import { TagsService } from './tags.service.js';

@Controller('tags')
export class TagsController {
  constructor(private readonly tags: TagsService) {}

  @Get()
  all() {
    return this.tags.all();
  }

  @Get('some')
  some(@Query('codes') codes: string) {
    return this.tags.some(codes.split(','));
  }

  @Get('unowned')
  unowned() {
    return this.tags.unowned();
  }

  @Get('weighted')
  weighted() {
    return this.tags.weighted();
  }

  @Get(':code')
  one(@Param('code') code: string) {
    return this.tags.one(code);
  }
}
