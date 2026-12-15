import { Module } from '@nestjs/common';
import { ArraysController } from './arrays.controller';
import { ObjectsController } from './objects.controller';

@Module({
  controllers: [ArraysController, ObjectsController],
})
export class AppModule {}
