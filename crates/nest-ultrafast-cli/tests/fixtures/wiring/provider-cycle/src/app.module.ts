import { Module } from '@nestjs/common';
import { AService } from './a.service';
import { BService } from './b.service';

@Module({
  providers: [AService, BService],
})
export class AppModule {}
