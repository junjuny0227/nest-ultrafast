import { Module } from '@nestjs/common';
import { ClassController } from './class.controller';
import { CounterService } from './counter.service';
import { InheritController } from './inherit.controller';
import { ReportService } from './report.service';
import { LoudGreeter, UserRepository } from './repositories';
import { ScopeController } from './scope.controller';
import { ScopeService } from './scope.service';

@Module({
  controllers: [ScopeController, ClassController, InheritController],
  providers: [ReportService, ScopeService, CounterService, UserRepository, LoudGreeter],
})
export class AppModule {}
