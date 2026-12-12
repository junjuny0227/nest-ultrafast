import { Module } from '@nestjs/common';
import { CoreModule } from '../core/core.module';
import { ItemsController } from './items.controller';
import { ItemsService } from './items.service';

@Module({
  imports: [CoreModule],
  controllers: [ItemsController],
  providers: [ItemsService],
})
export class ItemsModule {}
