import { Module } from '@nestjs/common';
import { ConfigModule } from '@nestjs/config';
import { CatsController } from './cats.controller.js';
import { catsConfig } from './cats.config.js';

@Module({
  imports: [ConfigModule.forFeature(catsConfig)],
  controllers: [CatsController],
})
export class CatsModule {}
