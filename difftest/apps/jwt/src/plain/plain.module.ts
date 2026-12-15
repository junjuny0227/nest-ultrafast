import { Module } from '@nestjs/common';
import { PlainController } from './plain.controller';

// Imports no JwtModule: `JwtService` comes from the global one.
@Module({
  controllers: [PlainController],
})
export class PlainModule {}
