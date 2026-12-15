import { Module } from '@nestjs/common';
import { OwnController } from './own.controller';
import { PassController } from './pass.controller';
import { ReqController } from './req.controller';

@Module({
  controllers: [ReqController, PassController, OwnController],
})
export class AppModule {}
