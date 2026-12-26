import { Module } from '@nestjs/common';
import { WireController } from './wire.controller.js';

@Module({ controllers: [WireController] })
export class AppModule {}
