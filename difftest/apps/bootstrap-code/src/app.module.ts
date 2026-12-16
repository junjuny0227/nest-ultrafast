import { Module } from '@nestjs/common';
import { CodeController, HealthController } from './code.controller';
import { StartupService } from './startup.service';

@Module({
  controllers: [CodeController, HealthController],
  providers: [StartupService],
})
export class AppModule {}
