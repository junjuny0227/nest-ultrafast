import { Injectable, OnApplicationBootstrap, OnModuleInit } from '@nestjs/common';
import { EventEmitter2 } from '@nestjs/event-emitter';
import { JournalService } from '../journal/journal.service';
import type { Order } from './order';

@Injectable()
export class OrdersService implements OnModuleInit, OnApplicationBootstrap {
  private orders: Order[] = [];
  /** What `emit()` returned in the lifecycle hooks: whether a listener was there. */
  readonly startup: { init: boolean; bootstrap: boolean } = { init: false, bootstrap: false };

  constructor(
    private readonly events: EventEmitter2,
    private readonly journal: JournalService,
  ) {}

  onModuleInit() {
    this.startup.init = this.events.emit('app.started', 'init');
  }

  onApplicationBootstrap() {
    this.startup.bootstrap = this.events.emit('app.started', 'bootstrap');
  }

  startupState() {
    return this.startup;
  }

  create(item: string, total: number) {
    const order = { id: this.orders.length + 1, item, total, status: 'new' };
    this.orders.push(order);
    this.journal.add(`service: emit order.created #${order.id}`);
    const delivered = this.events.emit('order.created', order);
    this.journal.add(`service: emitted (${delivered})`);
    return { order, delivered, journal: this.journal.take() };
  }

  cancel(id: number) {
    const order = this.orders.find((o) => o.id === id);
    if (!order) return { delivered: this.events.emit('order.cancelled', { id, status: 'unknown' }), journal: this.journal.take() };
    order.status = 'cancelled';
    const delivered = this.events.emit('order.cancelled', order, 'by request');
    return { order, delivered, journal: this.journal.take() };
  }

  async price(id: number) {
    const order = this.orders.find((o) => o.id === id);
    const results = await this.events.emitAsync('order.priced', order);
    return { results, journal: this.journal.take() };
  }
}
