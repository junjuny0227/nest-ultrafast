import { Controller, Get, NotFoundException, Param, ParseIntPipe } from '@nestjs/common';
import { PrismaService } from './prisma.service.js';

@Controller('boards')
export class BoardsController {
  constructor(private readonly prisma: PrismaService) {}

  @Get('usage/:userId')
  async usage(@Param('userId') userId: string) {
    const owned = {
      project: {
        organization: {
          members: {
            some: { userId, role: 'OWNER' as const },
          },
        },
      },
    };
    const boards = await this.prisma.board.count({ where: owned });
    const payload = await this.prisma.board.aggregate({ _sum: { payloadBytes: true }, where: owned });
    const files = await this.prisma.boardFile.aggregate({
      _sum: { size: true },
      where: { board: owned },
    });
    return { boards, payload: payload._sum.payloadBytes ?? 0, files: files._sum.size ?? 0 };
  }

  @Get('stats')
  async stats() {
    return await this.prisma.board.aggregate({
      _count: { _all: true, publicShareToken: true },
      _avg: { revision: true, payloadBytes: true },
      _min: { title: true, updatedAt: true },
      _max: { revision: true },
      _sum: { revision: true },
      where: { revision: { gt: 0 } },
    });
  }

  @Get('empty-stats')
  async emptyStats() {
    return await this.prisma.board.aggregate({ _sum: { payloadBytes: true }, _avg: { revision: true }, _count: true, where: { title: 'none' } });
  }

  @Get(':id')
  async board(@Param('id', ParseIntPipe) id: number) {
    const board = await this.prisma.board.findUnique({
      where: { id },
      include: {
        project: {
          select: {
            id: true,
            name: true,
            organizationId: true,
            organization: { select: { id: true, name: true, slug: true } },
            keyVersion: true,
            members: {
              where: { userId: 'u1' },
              select: { id: true, userId: true, role: true, encryptedProjectKey: true },
            },
          },
        },
        files: { orderBy: { size: 'desc' }, select: { fileId: true, size: true } },
      },
    });
    if (!board) throw new NotFoundException('Board not found');
    return board;
  }

  @Get(':id/key')
  async key(@Param('id', ParseIntPipe) id: number) {
    const board = await this.prisma.board.findUniqueOrThrow({
      where: { id },
      select: {
        isPublic: false,
        revision: true,
        payloadBytes: true,
        project: { select: { keyVersion: true, organizationId: true } },
      },
    });
    return board;
  }

  @Get('shared/:token')
  async shared(@Param('token') token: string) {
    return await this.prisma.board.findFirst({
      where: { publicShareToken: token, isPublic: true },
      select: { id: true, title: true, project: { select: { name: true, organization: { select: { slug: true } } } } },
    });
  }
}
