import { Module } from '@nestjs/common';
import { ItemsController } from './items.controller';
import { ShortController } from './short.controller';

@Module({
  controllers: [ItemsController, ShortController],
})
export class ItemsModule {}
