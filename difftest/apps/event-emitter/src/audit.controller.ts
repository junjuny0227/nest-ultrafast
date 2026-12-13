import { Body, Controller, Get, Post } from '@nestjs/common';
import { EventEmitter2, OnEvent } from '@nestjs/event-emitter';
import { JournalService } from './journal/journal.service';
import type { Order } from './orders/order';

// A controller listens too (controllers are discovered after every provider), and
// emits events of its own.
@Controller('audit')
export class AuditController {
  constructor(
    private readonly events: EventEmitter2,
    private readonly journal: JournalService,
  ) {}

  @OnEvent('order.created', { priority: -10 })
  audit(order: Order) {
    this.journal.add(`audit: #${order.id} audited`);
  }

  @Get('journal')
  read() {
    return this.journal.take();
  }

  // Any event by name, with what emit() returns.
  @Post('emit')
  emit(@Body('event') event: string, @Body('payload') payload: unknown) {
    const delivered = this.events.emit(event, payload);
    return { event, delivered, journal: this.journal.take() };
  }

  @Post('emit-async')
  async emitAsync(@Body('event') event: string) {
    const results = await this.events.emitAsync(event);
    return { event, results };
  }
}
