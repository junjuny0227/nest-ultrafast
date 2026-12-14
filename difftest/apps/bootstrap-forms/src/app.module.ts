import { Module } from '@nestjs/common';
import { FormsController } from './forms.controller';
import { StartupService } from './startup.service';

@Module({
  controllers: [FormsController],
  providers: [StartupService],
})
export class AppModule {}
