import { Controller, Get, Param, ParseIntPipe, Query } from '@nestjs/common';
import { PrismaService } from './prisma.service.js';

@Controller('posts')
export class PostsController {
  constructor(private readonly prisma: PrismaService) {}

  @Get()
  async list(@Query('published') published?: string) {
    const posts = await this.prisma.post.findMany({
      where: published === undefined ? {} : { published: published === 'yes' },
      orderBy: [{ views: 'desc' }],
      select: { id: true, title: true, views: true, postedAt: true, authorId: true },
    });
    return { count: posts.length, posts };
  }

  @Get('title/:part')
  async titled(@Param('part') part: string) {
    return await this.prisma.post.findMany({ where: { title: { contains: part } }, orderBy: { id: 'asc' } });
  }

  @Get('by/:author')
  async byAuthor(@Param('author', ParseIntPipe) author: number) {
    const first = await this.prisma.post.findFirst({ where: { authorId: author, postedAt: { not: null } }, orderBy: { postedAt: 'asc' } });
    const total = await this.prisma.post.count({ where: { authorId: author } });
    return { first, total };
  }

  @Get(':id')
  async one(@Param('id', ParseIntPipe) id: number) {
    return await this.prisma.post.findUniqueOrThrow({ where: { id } });
  }
}
