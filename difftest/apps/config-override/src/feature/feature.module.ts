import { Module } from '@nestjs/common';
import { ConfigModule } from '@nestjs/config';
import { FeatureController } from './feature.controller.js';

// forRoot() is not global here: importing ConfigModule gives this module ConfigService.
@Module({
  imports: [ConfigModule],
  controllers: [FeatureController],
})
export class FeatureModule {}
