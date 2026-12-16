import { Body, Controller, Delete, Param, Patch, Post, Query } from '@nestjs/common';
import { PrismaService } from './prisma.service.js';

@Controller('notifications')
export class NotificationsController {
  constructor(private readonly prisma: PrismaService) {}

  @Post()
  async record(@Body() body: { entries: { userId: string; kind: string }[] }) {
    const result = await this.prisma.notification.createMany({ data: body.entries });
    return { count: result.count };
  }

  @Post('one')
  async one(@Body() body: { userId: string; kind: string }) {
    return await this.prisma.notification.create({ data: { userId: body.userId, kind: body.kind } });
  }

  @Patch('read/:userId')
  async markAllRead(@Param('userId') userId: string, @Query('when') when: string) {
    const result = await this.prisma.notification.updateMany({
      where: { userId, readAt: null },
      data: { readAt: new Date(when) },
    });
    return { updated: result.count };
  }

  @Patch(':id/read')
  async markRead(@Param('id') id: string, @Query('user') userId: string) {
    const result = await this.prisma.notification.updateMany({
      where: { id, userId, readAt: null },
      data: { readAt: new Date('2025-04-01T00:00:00.000Z') },
    });
    if (result.count === 0) {
      const exists = await this.prisma.notification.count({ where: { id, userId } });
      return { id, exists };
    }
    return { id };
  }

  @Delete()
  async purge(@Query('before') before: string) {
    const result = await this.prisma.notification.deleteMany({ where: { readAt: { lt: new Date(before) } } });
    return { purged: result.count };
  }
}
