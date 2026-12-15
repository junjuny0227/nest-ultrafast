import { Module } from '@nestjs/common';
import { ConfigModule } from '@nestjs/config';
import { CatsController } from './cats.controller';
import { CatsService, LoggingService, OrderedService, PlainChild } from './cats.service';

@Module({
  imports: [ConfigModule.forRoot()],
  controllers: [CatsController],
  providers: [CatsService, LoggingService, OrderedService, PlainChild],
})
export class AppModule {}
