import { Module } from '@nestjs/common';
import { AppController } from './app.controller';
import { CatsModule } from './cats/cats.module';
import { CounterService } from './counter.service';
import { StatsModule } from './stats/stats.module';

@Module({
  imports: [CatsModule, StatsModule],
  controllers: [AppController],
  providers: [CounterService],
})
export class AppModule {}
