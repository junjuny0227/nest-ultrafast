import { Module } from '@nestjs/common';
import { CatsModule } from '../cats/cats.module';
import { CoreModule } from '../core/core.module';
import { CounterService } from '../counter.service';
import { StatsController } from './stats.controller';
import { StatsService } from './stats.service';

@Module({
  imports: [CatsModule, CoreModule],
  controllers: [StatsController],
  providers: [StatsService, CounterService],
})
export class StatsModule {}
