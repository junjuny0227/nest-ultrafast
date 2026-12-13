import { Injectable } from '@nestjs/common';
import { OnEvent } from '@nestjs/event-emitter';
import { JournalService } from '../journal/journal.service';
import type { Order } from '../orders/order';

@Injectable()
export class ShippingListener {
  constructor(private readonly journal: JournalService) {}

  // Same priority as OrdersListener's plain listener: this module's provider is
  // discovered first, so it runs first.
  @OnEvent('order.created')
  ship(order: Order) {
    this.journal.add(`shipping: ship #${order.id}`);
  }

  // Two events on one method.
  @OnEvent('order.cancelled')
  @OnEvent('order.created', { priority: -10 })
  track(order: Order) {
    this.journal.add(`shipping: track #${order.id} (${order.status})`);
  }

  @OnEvent('order.priced')
  price(order: Order) {
    return order.total * 2;
  }
}
