import { Module } from '@nestjs/common';
import { NamesController } from './names.controller.js';
import { RepliesController } from './replies.controller.js';
import { ResultsController } from './results.controller.js';

@Module({ controllers: [NamesController, ResultsController, RepliesController] })
export class AppModule {}
