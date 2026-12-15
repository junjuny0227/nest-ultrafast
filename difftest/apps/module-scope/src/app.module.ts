import { Module } from '@nestjs/common';
import { ClassController } from './class.controller';
import { CounterService } from './counter.service';
import { ReportService } from './report.service';
import { ScopeController } from './scope.controller';
import { ScopeService } from './scope.service';

@Module({
  controllers: [ScopeController, ClassController],
  providers: [ReportService, ScopeService, CounterService],
})
export class AppModule {}
