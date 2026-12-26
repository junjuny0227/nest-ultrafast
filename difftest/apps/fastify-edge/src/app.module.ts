import { Module } from '@nestjs/common';
import { JwtModule } from '@nestjs/jwt';
import { BodyController } from './body.controller.js';
import { JwtController } from './jwt.controller.js';
import { ReplyController } from './reply.controller.js';
import { RequestController } from './request.controller.js';
import { RouteController } from './route.controller.js';

@Module({
  imports: [JwtModule.register({ secret: 'fastify-edge' })],
  controllers: [ReplyController, BodyController, RouteController, RequestController, JwtController],
})
export class AppModule {}
