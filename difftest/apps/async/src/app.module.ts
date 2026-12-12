import { Module } from '@nestjs/common';
import { AlphaService, BetaService } from './boot.services';
import { AsyncController } from './async.controller';
import { EventsService } from './events.service';
import { LedgerService } from './ledger.service';
import { TasksService } from './tasks.service';

@Module({
  controllers: [AsyncController],
  providers: [EventsService, AlphaService, BetaService, TasksService, LedgerService],
})
export class AppModule {}
