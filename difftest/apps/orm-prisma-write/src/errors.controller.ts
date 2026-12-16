import { Body, ConflictException, Controller, Delete, NotFoundException, Param, Patch, Post } from '@nestjs/common';
import { Prisma } from '@prisma/client';
import { PrismaService } from './prisma.service.js';

@Controller('errors')
export class ErrorsController {
  constructor(private readonly prisma: PrismaService) {}

  @Post('users')
  async create(@Body() body: { id: string; email: string; bio?: string }) {
    try {
      return await this.prisma.user.create({
        data: { id: body.id, email: body.email, name: 'E', profile: body.bio ? { create: { id: 'pr1', bio: body.bio } } : undefined },
        select: { id: true, email: true },
      });
    } catch (e) {
      if (e instanceof Prisma.PrismaClientKnownRequestError) {
        return { name: e.name, code: e.code, clientVersion: e.clientVersion, meta: e.meta };
      }
      throw e;
    }
  }

  @Post('notifications')
  async notify(@Body() body: { userId: string }) {
    try {
      const result = await this.prisma.notification.createMany({ data: [{ userId: 'u1', kind: 'ok' }, { userId: body.userId, kind: 'bad' }] });
      return { count: result.count };
    } catch (e) {
      if (e instanceof Prisma.PrismaClientKnownRequestError && e.code === 'P2003') {
        throw new ConflictException({ code: e.code, meta: e.meta });
      }
      throw e;
    }
  }

  @Patch('users/:id')
  async rename(@Param('id') id: string) {
    try {
      return await this.prisma.user.update({ where: { id }, data: { name: 'Renamed' }, select: { id: true, name: true } });
    } catch (e) {
      if (e instanceof Prisma.PrismaClientKnownRequestError && e.code === 'P2025') {
        throw new NotFoundException({ message: 'User not found', meta: e.meta });
      }
      throw e;
    }
  }

  @Post('posts')
  async post(@Body() body: { authorId: string }) {
    try {
      return await this.prisma.post.create({ data: { title: 'x', author: { connect: { id: body.authorId } } }, select: { title: true } });
    } catch (e) {
      if (e instanceof Prisma.PrismaClientKnownRequestError) {
        return { code: e.code, meta: e.meta };
      }
      throw e;
    }
  }

  @Delete('users/:id')
  async remove(@Param('id') id: string) {
    return await this.prisma.user.delete({ where: { id } });
  }

  @Post('find/:id')
  async find(@Param('id') id: string) {
    return await this.prisma.user.findUniqueOrThrow({ where: { id }, select: { id: true } });
  }
}
