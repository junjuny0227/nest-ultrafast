import { Module } from '@nestjs/common';
import { CatsService } from './cats.service';
import { LogsController } from './logs.controller';

@Module({
  controllers: [LogsController],
  providers: [CatsService],
})
export class AppModule {}
