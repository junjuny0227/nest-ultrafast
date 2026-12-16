import { Module } from '@nestjs/common';
import { ConfigModule } from '@nestjs/config';
import { PrismaService } from './prisma.service.js';
import { PostsController } from './posts.controller.js';
import { UsersController } from './users.controller.js';
import { UsersService } from './users.service.js';

@Module({
  imports: [ConfigModule.forRoot()],
  controllers: [UsersController, PostsController],
  providers: [PrismaService, UsersService],
})
export class AppModule {}
