import { Module } from '@nestjs/common';
import { ConfigModule } from '@nestjs/config';
import { ItemsController } from './items.controller.js';
import { PrismaService } from './prisma.service.js';

@Module({
  imports: [ConfigModule.forRoot()],
  controllers: [ItemsController],
  providers: [PrismaService],
})
export class AppModule {}
