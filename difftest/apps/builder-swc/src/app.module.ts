import { Module } from '@nestjs/common';
import { TypesController } from './types.controller';
import { ValidatedController } from './validated.controller';

@Module({ controllers: [TypesController, ValidatedController] })
export class AppModule {}
