import { Module } from '@nestjs/common';
import { ItemsController } from './items.controller';
import { MeController } from './me.controller';
import { PassedController } from './passed.controller';

@Module({
  controllers: [MeController, ItemsController, PassedController],
})
export class AppModule {}
