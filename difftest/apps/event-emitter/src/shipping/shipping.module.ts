import { Module } from '@nestjs/common';
import { ShippingListener } from './shipping.listener';

@Module({
  providers: [ShippingListener],
})
export class ShippingModule {}
