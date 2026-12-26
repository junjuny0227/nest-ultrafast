import { Body, Controller, Get, Param, Post, Query } from '@nestjs/common';
import { EventEmitter2 } from '@nestjs/event-emitter';
import { Heard } from './heard.service.js';

@Controller('events')
export class EventsController {
  constructor(
    private readonly events: EventEmitter2,
    private readonly heard: Heard,
  ) {}

  @Post('pet')
  async pet(@Body() body: unknown) {
    return { heard: await this.events.emitAsync('pet.created', body), lines: this.heard.all() };
  }

  @Get('query/:id')
  query(@Query() query: Record<string, string>, @Param('id') id: string) {
    return { heard: this.events.emit('query', query, id), nobody: this.events.emit('nobody', query), lines: this.heard.all() };
  }
}
