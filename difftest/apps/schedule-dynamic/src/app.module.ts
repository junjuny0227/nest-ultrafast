import { Module } from '@nestjs/common';
import { ScheduleModule } from '@nestjs/schedule';
import { EnvController } from './env.controller';
import { EnvJobs } from './env-jobs.service';
import { JobsController } from './jobs.controller';
import { LifecycleService } from './lifecycle.service';

@Module({
  imports: [ScheduleModule.forRoot()],
  controllers: [JobsController, EnvController],
  providers: [LifecycleService, EnvJobs],
})
export class AppModule {}
