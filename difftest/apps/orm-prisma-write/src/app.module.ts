import { Module } from '@nestjs/common';
import { ConfigModule } from '@nestjs/config';
import { ErrorsController } from './errors.controller.js';
import { FilesController } from './files.controller.js';
import { NotificationsController } from './notifications.controller.js';
import { PostsController } from './posts.controller.js';
import { PrismaService } from './prisma.service.js';
import { RawController } from './raw.controller.js';
import { UsersController } from './users.controller.js';

@Module({
  imports: [ConfigModule.forRoot()],
  controllers: [ErrorsController, UsersController, PostsController, FilesController, NotificationsController, RawController],
  providers: [PrismaService],
})
export class AppModule {}
