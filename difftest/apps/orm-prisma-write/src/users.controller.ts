import { Body, Controller, Delete, Get, Param, ParseIntPipe, Patch, Post, Put, Query } from '@nestjs/common';
import { PrismaService } from './prisma.service.js';

@Controller('users')
export class UsersController {
  constructor(private readonly prisma: PrismaService) {}

  @Post()
  async create(@Body() body: { id: string; email: string; name: string; bio?: string; titles?: string[] }) {
    return await this.prisma.user.create({
      data: {
        id: body.id,
        email: body.email,
        name: body.name,
        profile: body.bio ? { create: { bio: body.bio } } : undefined,
        posts: { create: (body.titles ?? []).map((title) => ({ title })) },
      },
      include: { profile: true, posts: { orderBy: { title: 'asc' } } },
    });
  }

  @Post('plain')
  async createPlain(@Body() body: { id: string; email: string; name: string }) {
    return await this.prisma.user.create({
      data: { id: body.id, email: body.email, name: body.name, createdAt: new Date('2025-06-01T12:00:00.000Z') },
      select: { id: true, email: true, credits: true, rating: true, createdAt: true },
    });
  }

  @Patch(':id/credits')
  async credits(@Param('id') id: string, @Query('by', ParseIntPipe) by: number) {
    return await this.prisma.user.update({
      where: { id },
      data: { credits: { increment: by }, rating: { multiply: 2 } },
      select: { id: true, credits: true, rating: true },
    });
  }

  @Patch(':id/spend')
  async spend(@Param('id') id: string, @Query('by', ParseIntPipe) by: number) {
    return await this.prisma.user.update({
      where: { id },
      data: { credits: { decrement: by }, rating: { divide: 4 } },
      select: { credits: true, rating: true, id: true },
    });
  }

  @Patch(':id/touch')
  async touch(@Param('id') id: string) {
    // Returned, not awaited: the async method's promise adopts Prisma's and runs it.
    return this.prisma.user.update({ where: { id }, data: { credits: { increment: 1 } }, select: { id: true, credits: true } });
  }

  @Patch(':id')
  async rename(@Param('id') id: string, @Body() body: { name: string }) {
    const updated = await this.prisma.user.update({
      where: { id },
      data: { name: body.name.trim() },
      select: { id: true, name: true, email: true },
    });
    return updated;
  }

  @Put(':id/profile')
  async profile(@Param('id') id: string, @Body() body: { bio: string }) {
    return await this.prisma.user.update({
      where: { id },
      data: { profile: { upsert: { create: { bio: body.bio }, update: { bio: body.bio } } } },
      select: { id: true, profile: { select: { bio: true, userId: true } } },
    });
  }

  @Delete(':id/profile')
  async dropProfile(@Param('id') id: string) {
    return await this.prisma.user.update({
      where: { id },
      data: { profile: { delete: true } },
      include: { profile: true },
    });
  }

  @Delete(':id')
  async remove(@Param('id') id: string) {
    const removed = await this.prisma.user.delete({ where: { id }, select: { id: true, email: true } });
    return { removed };
  }

  @Get()
  async all() {
    return await this.prisma.user.findMany({ orderBy: { id: 'asc' }, select: { id: true, email: true, name: true, credits: true } });
  }
}
