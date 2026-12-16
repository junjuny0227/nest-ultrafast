import { Module } from '@nestjs/common';
import { ConfigModule } from '@nestjs/config';
import { BoardsController } from './boards.controller.js';
import { LedgerController } from './ledger.controller.js';
import { PrismaService } from './prisma.service.js';
import { WorkspacesController } from './workspaces.controller.js';
import { WorkspacesService } from './workspaces.service.js';

@Module({
  imports: [ConfigModule.forRoot()],
  controllers: [WorkspacesController, BoardsController, LedgerController],
  providers: [PrismaService, WorkspacesService],
})
export class AppModule {}
