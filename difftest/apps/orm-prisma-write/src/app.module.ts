import { Module } from '@nestjs/common';
import { ConfigModule } from '@nestjs/config';
import { FilesController } from './files.controller.js';
import { NotificationsController } from './notifications.controller.js';
import { PostsController } from './posts.controller.js';
import { PrismaService } from './prisma.service.js';
import { UsersController } from './users.controller.js';

@Module({
  imports: [ConfigModule.forRoot()],
  controllers: [UsersController, PostsController, FilesController, NotificationsController],
  providers: [PrismaService],
})
export class AppModule {}
