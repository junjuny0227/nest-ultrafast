import { Body, Controller, Get, HttpException, Post } from '@nestjs/common';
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

  // What emit() throws and emitAsync() rejects with, caught: emit('error') without a
  // listener throws an Error, emitAsync('error') rejects with a plain string.
  @Post('emit/caught')
  emitCaught(@Body('event') event: string, @Body('payload') payload: unknown) {
    try {
      return { delivered: this.events.emit(event, payload) };
    } catch (e: any) {
      return {
        error: e instanceof Error,
        http: e instanceof HttpException,
        string: String(e),
        message: e.message,
        name: e.name,
        either: e instanceof Error ? e.message : String(e),
      };
    }
  }

  @Post('emit-async/caught')
  async emitAsyncCaught(@Body('event') event: string) {
    try {
      return { results: await this.events.emitAsync(event) };
    } catch (e: any) {
      return {
        error: e instanceof Error,
        http: e instanceof HttpException,
        typeError: e instanceof TypeError,
        string: String(e),
        template: `${e}`,
        toString: e.toString(),
        message: e.message,
        name: e.name,
        optional: e?.message,
        either: e instanceof Error ? e.message : String(e),
      };
    }
  }

  // Only what kind of value it is: no text read.
  @Post('emit-async/kind')
  async emitAsyncKind(@Body('event') event: string) {
    try {
      return { results: await this.events.emitAsync(event) };
    } catch (e) {
      return { error: e instanceof Error, http: e instanceof HttpException };
    }
  }

  @Post('emit-async/narrowed')
  async emitAsyncNarrowed(@Body('event') event: string) {
    try {
      return { results: await this.events.emitAsync(event) };
    } catch (e) {
      const text = e instanceof Error ? e.message : String(e);
      if (e instanceof HttpException) return { status: e.getStatus(), text };
      return { text };
    }
  }

  @Post('emit-async/rethrown')
  async emitAsyncRethrown(@Body('event') event: string) {
    try {
      return { results: await this.events.emitAsync(event) };
    } catch (e) {
      throw e;
    }
  }
}
