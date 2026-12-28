import { Module } from '@nestjs/common';
import { PipesController } from './pipes.controller';
import { TypesController } from './types.controller';

@Module({ controllers: [PipesController, TypesController] })
export class AppModule {}
