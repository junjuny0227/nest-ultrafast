import { Module } from '@nestjs/common';
import { ItemsController } from './items.controller';
import { MeController } from './me.controller';
import { ChangedController, PassedController } from './passed.controller';

@Module({
  controllers: [MeController, ItemsController, PassedController, ChangedController],
})
export class AppModule {}
