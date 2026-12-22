import { Module } from '@nestjs/common';
import { CrashService } from './crash.service';
import { TimersController } from './timers.controller';

@Module({
  controllers: [TimersController],
  providers: [CrashService],
})
export class AppModule {}
