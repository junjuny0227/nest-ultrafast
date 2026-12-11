import { Module } from '@nestjs/common';
import { CatsService } from './cats.service';

@Module({
  imports: [CatsService],
})
export class CatsModule {}
