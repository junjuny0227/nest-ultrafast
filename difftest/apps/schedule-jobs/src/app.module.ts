import { Module } from '@nestjs/common';
import { ScheduleModule } from '@nestjs/schedule';
import { ErrorsService } from './errors.service';
import { OverlapService } from './overlap.service';

@Module({
  imports: [ScheduleModule.forRoot()],
  providers: [ErrorsService, OverlapService],
})
export class AppModule {}
