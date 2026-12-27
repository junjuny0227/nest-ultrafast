import { Controller, Get, Module } from '@nestjs/common';
import { EnhancedGateway } from './enhanced/enhanced.gateway.js';
import { FlowGateway } from './flow.gateway.js';
import { FilteredHooksGateway, HooksGateway } from './hooks.gateway.js';
import { NotificationsController } from './notifications/notifications.controller.js';
import { NotificationsGateway } from './notifications/notifications.gateway.js';
import { NotificationsService } from './notifications/notifications.service.js';
import { ResultsGateway } from './results.gateway.js';

/** ws.mjs asks this between steps: it is answered once no other code of the application runs. */
@Controller('turn')
class TurnController {
  @Get()
  turn(): string {
    return 'turn';
  }
}

@Module({
  controllers: [NotificationsController, TurnController],
  providers: [ResultsGateway, EnhancedGateway, HooksGateway, FilteredHooksGateway, FlowGateway, NotificationsGateway, NotificationsService],
})
export class AppModule {}
