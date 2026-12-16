import { Module } from '@nestjs/common';
import { AppLogger } from './app.logger';
import { ItemsController } from './items.controller';
import { ItemsService } from './items.service';

@Module({
  controllers: [ItemsController],
  providers: [AppLogger, ItemsService],
})
export class AppModule {}
