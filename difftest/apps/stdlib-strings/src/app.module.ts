import { Module } from '@nestjs/common';
import { DynamicController } from './dynamic.controller';
import { NumbersController } from './numbers.controller';
import { StringsController } from './strings.controller';

@Module({
  controllers: [StringsController, NumbersController, DynamicController],
})
export class AppModule {}
