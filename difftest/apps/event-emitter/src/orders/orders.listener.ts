import { BadRequestException, Injectable } from '@nestjs/common';
import { OnEvent } from '@nestjs/event-emitter';
import { JournalService } from '../journal/journal.service';
import type { Order } from './order';

@Injectable()
export class OrdersListener {
  constructor(private readonly journal: JournalService) {}

  @OnEvent('order.created')
  created(order: Order) {
    this.journal.add(`orders: created #${order.id} ${order.item}`);
  }

  // A higher priority runs earlier.
  @OnEvent('order.created', { priority: 10 })
  validate(order: Order) {
    this.journal.add(`orders: validate #${order.id} (priority 10)`);
  }

  // Prepended listeners go before the others; among them the higher priority is
  // prepended last, so it runs first.
  @OnEvent('order.created', { prependListener: true })
  early(order: Order) {
    this.journal.add(`orders: early #${order.id} (prepended)`);
  }

  @OnEvent('order.created', { prependListener: true, priority: 5 })
  earliest(order: Order) {
    this.journal.add(`orders: earliest #${order.id} (prepended, priority 5)`);
  }

  // A listener that throws (any error): Nest logs it, the others and the emitter go on.
  @OnEvent('order.created', { priority: 1, suppressErrors: true })
  failing(order: Order) {
    this.journal.add(`orders: failing #${order.id}`);
    throw new BadRequestException(`order #${order.id} failed`);
  }

  // An async listener: it runs up to its first await during emit(), the rest later.
  @OnEvent('order.created', { priority: -1 })
  async later(order: Order) {
    this.journal.add(`orders: later #${order.id} starts`);
    await Promise.resolve();
    this.journal.add(`orders: later #${order.id} resumes`);
  }

  @OnEvent('order.cancelled')
  cancelled(order: Order, reason: string) {
    this.journal.add(`orders: cancelled #${order.id} ${reason}`);
  }

  @OnEvent('order.priced', { priority: 1 })
  async price(order: Order) {
    await Promise.resolve();
    return order.total + 1;
  }

  @OnEvent('order.priced')
  priceFails(order: Order) {
    throw new BadRequestException(`no price for #${order.id}`);
  }

  // Errors listeners throw, which Nest logs as `ERROR [Event] <message>` and the stack
  // (difftest/logs.mjs): an Error of the application, one whose message has two lines,
  // a TypeError the application makes, one with an empty message, and, with no order,
  // the TypeErrors V8 raises (whose text nest-ultrafast does not reproduce).
  @OnEvent('order.flagged', { priority: 3 })
  flagged(order: Order) {
    this.journal.add(`orders: flagged #${order.id}`);
    throw new Error(`order #${order.id} flagged`);
  }

  @OnEvent('order.flagged', { priority: 2 })
  flaggedTwice(order: Order) {
    throw new Error(`order #${order.id} flagged\nreview it`);
  }

  @OnEvent('order.flagged', { priority: 1 })
  flaggedTotal(order: Order) {
    if (order.total < 0) throw new TypeError(`negative total ${order.total}`);
    throw new RangeError('');
  }
}
