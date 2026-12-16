import { Module } from '@nestjs/common';
import { ConfigModule } from '@nestjs/config';
import { LimitsService } from './limits.service.js';
import { PrismaService } from './prisma.service.js';
import { WorkspacesController } from './workspaces.controller.js';
import { WorkspacesService } from './workspaces.service.js';

@Module({
  imports: [ConfigModule.forRoot()],
  controllers: [WorkspacesController],
  providers: [PrismaService, LimitsService, WorkspacesService],
})
export class AppModule {}
