import { Module } from '@nestjs/common';
import { GuardedController } from './guarded.controller';

@Module({
  controllers: [GuardedController],
})
export class GuardsModule {}
