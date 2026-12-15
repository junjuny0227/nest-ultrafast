import { Module } from '@nestjs/common';
import { CatsController } from './cats.controller';
import { NodeController } from './node.controller';

@Module({
  controllers: [CatsController, NodeController],
})
export class AppModule {}
