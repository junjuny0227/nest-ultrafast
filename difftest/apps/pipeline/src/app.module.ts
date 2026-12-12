import { Module } from '@nestjs/common';
import { CoreModule } from './core/core.module';
import { ItemsModule } from './items/items.module';

@Module({
  imports: [CoreModule, ItemsModule],
})
export class AppModule {}
