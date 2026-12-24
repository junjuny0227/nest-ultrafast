import { Module } from '@nestjs/common';
import { CoreModule } from './core/core.module';
import { CyclesController } from './cycles/cycles.controller';
import { DepthController } from './depth/depth.controller';
import { DepthService } from './depth/depth.service';
import { ItemsModule } from './items/items.module';

@Module({
  imports: [CoreModule, ItemsModule],
  controllers: [CyclesController, DepthController],
  providers: [DepthService],
})
export class AppModule {}
