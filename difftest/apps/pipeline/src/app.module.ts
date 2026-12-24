import { Module } from '@nestjs/common';
import { CoreModule } from './core/core.module';
import { CyclesController } from './cycles/cycles.controller';
import { ItemsModule } from './items/items.module';

@Module({
  imports: [CoreModule, ItemsModule],
  controllers: [CyclesController],
})
export class AppModule {}
