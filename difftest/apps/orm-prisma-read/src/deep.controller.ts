import { Body, Controller, Get, Post } from '@nestjs/common';
import { type Prisma } from '@prisma/client';
import { PrismaService } from './prisma.service.js';

/** Query arguments that nest deeply: none may end the process. */
@Controller('deep')
export class DeepController {
  constructor(private readonly prisma: PrismaService) {}

  @Get()
  async read() {
    return await this.prisma.user.findMany({ where: { id: 1 }, select: { id: true, profile: true } });
  }

  @Post('profile')
  async profile(@Body() body: { doc: Prisma.InputJsonValue }) {
    return await this.prisma.user.update({ where: { id: 1 }, data: { profile: body.doc }, select: { id: true } });
  }

  @Post('where')
  async where(@Body() body: { where: Prisma.UserWhereInput }) {
    return await this.prisma.user.findMany({ where: body.where, select: { id: true } });
  }
}
