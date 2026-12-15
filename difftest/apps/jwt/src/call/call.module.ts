import { Module } from '@nestjs/common';
import { JwtModule } from '@nestjs/jwt';
import { CallController } from './call.controller';

// `JwtModule` by itself: no module options, a secret per call.
@Module({
  imports: [JwtModule],
  controllers: [CallController],
})
export class CallModule {}
