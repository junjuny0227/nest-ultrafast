import { Module } from '@nestjs/common';
import { CatsService } from './cats.service';

@Module({
  exports: [CatsService],
})
export class CatsModule {}
