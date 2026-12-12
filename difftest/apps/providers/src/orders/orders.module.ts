import { Module } from '@nestjs/common';
import { CounterModule } from '../counter/counter.module';
import { OrdersController } from './orders.controller';
import { OrdersService } from './orders.service';

@Module({
  imports: [CounterModule.register({ name: 'orders', start: 1, step: 5 })],
  controllers: [OrdersController],
  providers: [OrdersService],
})
export class OrdersModule {}
