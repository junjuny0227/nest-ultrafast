import { Module } from '@nestjs/common';
import { EventEmitterModule } from '@nestjs/event-emitter';
import { AuditController } from './audit.controller';
import { JournalModule } from './journal/journal.module';
import { OrdersModule } from './orders/orders.module';
import { ShippingModule } from './shipping/shipping.module';

@Module({
  imports: [EventEmitterModule.forRoot(), JournalModule, ShippingModule, OrdersModule],
  controllers: [AuditController],
})
export class AppModule {}
