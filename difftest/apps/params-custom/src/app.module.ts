import { Module } from '@nestjs/common';
import { ItemsController } from './items.controller';
import { MeController } from './me.controller';

@Module({
  controllers: [MeController, ItemsController],
})
export class AppModule {}
