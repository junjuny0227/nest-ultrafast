import { Module } from '@nestjs/common';
import { CatsController } from './cats.controller';
import { CatsService, LoggingService, OrderedService, PlainChild } from './cats.service';

@Module({
  controllers: [CatsController],
  providers: [CatsService, LoggingService, OrderedService, PlainChild],
})
export class AppModule {}
