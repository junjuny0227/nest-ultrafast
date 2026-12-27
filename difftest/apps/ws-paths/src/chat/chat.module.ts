import { Module } from '@nestjs/common';
import { ChatController } from './chat.controller.js';
import { ChatGateway } from './chat.gateway.js';
import { ChatService } from './chat.service.js';
import { StatsGateway } from './stats.gateway.js';

@Module({
  controllers: [ChatController],
  providers: [ChatGateway, StatsGateway, ChatService],
})
export class ChatModule {}
