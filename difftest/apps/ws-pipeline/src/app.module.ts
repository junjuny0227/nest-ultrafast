import { Module } from '@nestjs/common';
import { EnhancedGateway } from './enhanced/enhanced.gateway.js';
import { FlowGateway } from './flow.gateway.js';
import { FilteredHooksGateway, HooksGateway } from './hooks.gateway.js';
import { NotificationsController } from './notifications/notifications.controller.js';
import { NotificationsGateway } from './notifications/notifications.gateway.js';
import { NotificationsService } from './notifications/notifications.service.js';
import { ResultsGateway } from './results.gateway.js';

@Module({
  controllers: [NotificationsController],
  providers: [ResultsGateway, EnhancedGateway, HooksGateway, FilteredHooksGateway, FlowGateway, NotificationsGateway, NotificationsService],
})
export class AppModule {}
