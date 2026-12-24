import { Module } from '@nestjs/common';
import { ItemsController } from './items.controller.js';
import { PlainController } from './plain.controller.js';
import { OutController } from './out.controller.js';

@Module({ controllers: [ItemsController, PlainController, OutController] })
export class AppModule {}
