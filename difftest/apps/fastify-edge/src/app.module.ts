import { Module } from '@nestjs/common';
import { BodyController } from './body.controller.js';
import { ReplyController } from './reply.controller.js';
import { RequestController } from './request.controller.js';
import { RouteController } from './route.controller.js';

@Module({
  controllers: [ReplyController, BodyController, RouteController, RequestController],
})
export class AppModule {}
