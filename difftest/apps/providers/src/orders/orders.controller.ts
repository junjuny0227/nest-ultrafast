import { Controller, Get } from '@nestjs/common';
import { OrdersService } from './orders.service';

@Controller('orders')
export class OrdersController {
  constructor(private readonly service: OrdersService) {}

  @Get('next')
  next() {
    return this.service.next();
  }

  @Get('label')
  label() {
    return this.service.label();
  }

  @Get('flags')
  flags() {
    return this.service.flags();
  }
}
