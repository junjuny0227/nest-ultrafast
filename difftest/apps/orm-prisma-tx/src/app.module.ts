import { Module } from '@nestjs/common';
import { ConfigModule } from '@nestjs/config';
import { AuditsController } from './audits.controller.js';
import { AuditsService } from './audits.service.js';
import { LimitsService } from './limits.service.js';
import { PrismaService } from './prisma.service.js';
import { WorkspacesController } from './workspaces.controller.js';
import { WorkspacesService } from './workspaces.service.js';

@Module({
  imports: [ConfigModule.forRoot()],
  controllers: [WorkspacesController, AuditsController],
  providers: [PrismaService, LimitsService, WorkspacesService, AuditsService],
})
export class AppModule {}
