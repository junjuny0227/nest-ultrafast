import { Module } from '@nestjs/common';
import { ConfigModule } from '@nestjs/config';
import { StatusController } from './status.controller';

@Module({
  imports: [ConfigModule.forRoot()],
  controllers: [StatusController],
})
export class AppModule {}
