import { Module } from '@nestjs/common';
import { NamedController } from './named.controller';
import { LongOnlyController } from './long-only.controller';

@Module({ controllers: [NamedController, LongOnlyController] })
export class LimitsModule {}
