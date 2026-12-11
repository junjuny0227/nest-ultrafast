import { Module } from '@nestjs/common';
import { AppController } from './app.controller';
import { CatsController } from './cats.controller';
import { ItemsController } from './items.controller';

@Module({
  imports: [],
  controllers: [AppController, CatsController, ItemsController],
})
export class AppModule {}
