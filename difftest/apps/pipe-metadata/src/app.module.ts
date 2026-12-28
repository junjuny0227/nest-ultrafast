import { Module } from '@nestjs/common';
import { PipesController } from './pipes.controller';
import { TypesController } from './types.controller';
import { ValidatedController } from './validated.controller';

@Module({ controllers: [PipesController, TypesController, ValidatedController] })
export class AppModule {}
