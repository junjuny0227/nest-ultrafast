import { Module } from '@nestjs/common';
import { CatsController } from './cats.controller';
import { LoggerService } from './logger.service';

@Module({
  controllers: [CatsController],
  providers: [LoggerService],
})
export class AppModule {}
