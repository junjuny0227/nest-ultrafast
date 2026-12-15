import { Module } from '@nestjs/common';
import { DatesController } from './dates.controller';
import { SettersController } from './setters.controller';

@Module({
  controllers: [DatesController, SettersController],
})
export class AppModule {}
