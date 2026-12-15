import { Module } from '@nestjs/common';
import { LoopsController } from './loops.controller';
import { PatternsController } from './patterns.controller';
import { SyntaxService } from './syntax.service';
import { ValuesController } from './values.controller';

@Module({
  controllers: [PatternsController, LoopsController, ValuesController],
  providers: [SyntaxService],
})
export class AppModule {}
