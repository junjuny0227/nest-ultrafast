import { Module } from '@nestjs/common';
import { ItemsController } from './items.controller';
import { StartupService } from './startup.service';

@Module({
  controllers: [ItemsController],
  providers: [StartupService],
})
export class AppModule {}
