import { Body, Controller, Get, Param, ParseIntPipe, Post } from '@nestjs/common';
import { OrdersService } from './orders.service';

@Controller('orders')
export class OrdersController {
  constructor(private readonly orders: OrdersService) {}

  @Get('startup')
  startup() {
    return this.orders.startupState();
  }

  @Post()
  create(@Body('item') item: string, @Body('total') total: number) {
    return this.orders.create(item, total);
  }

  @Post(':id/cancel')
  cancel(@Param('id', ParseIntPipe) id: number) {
    return this.orders.cancel(id);
  }

  @Get(':id/price')
  price(@Param('id', ParseIntPipe) id: number) {
    return this.orders.price(id);
  }
}
