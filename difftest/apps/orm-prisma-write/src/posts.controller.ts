import { Body, Controller, Delete, Param, Patch, Post } from '@nestjs/common';
import { PrismaService } from './prisma.service.js';

@Controller('posts')
export class PostsController {
  constructor(private readonly prisma: PrismaService) {}

  @Post()
  async create(@Body() body: { title: string; authorId: string; tags: string[] }) {
    return await this.prisma.post.create({
      data: {
        title: body.title,
        author: { connect: { id: body.authorId } },
        tags: { connectOrCreate: body.tags.map((name) => ({ where: { name }, create: { name } })) },
      },
      select: { title: true, views: true, published: true, authorId: true, tags: { select: { name: true }, orderBy: { name: 'asc' } } },
    });
  }

  @Patch(':id/tags')
  async setTags(@Param('id') id: string, @Body() body: { tags: number[] }) {
    return await this.prisma.post.update({
      where: { id },
      data: { tags: { set: body.tags.map((tagId) => ({ id: tagId })) } },
      select: { id: true, tags: { select: { id: true, name: true }, orderBy: { id: 'asc' } } },
    });
  }

  @Patch(':id/connect')
  async connect(@Param('id') id: string, @Body() body: { tag: number }) {
    return await this.prisma.post.update({
      where: { id },
      data: { tags: { connect: [{ id: body.tag }] }, views: { increment: 1 } },
      include: { tags: { orderBy: { id: 'asc' } } },
    });
  }

  @Patch(':id/disconnect')
  async disconnect(@Param('id') id: string, @Body() body: { tag: number }) {
    return await this.prisma.post.update({
      where: { id },
      data: { tags: { disconnect: { id: body.tag } } },
      select: { id: true, tags: { select: { id: true } } },
    });
  }

  @Patch(':id/orphan')
  async orphan(@Param('id') id: string) {
    return await this.prisma.post.update({
      where: { id },
      data: { author: { disconnect: true }, published: false },
      select: { id: true, authorId: true, published: true },
    });
  }

  @Patch(':id/author')
  async author(@Param('id') id: string, @Body() body: { authorId: string }) {
    return await this.prisma.post.update({
      where: { id },
      data: { author: { connect: { id: body.authorId } } },
      select: { id: true, author: { select: { id: true, name: true } } },
    });
  }

  @Post('publish')
  async publish(@Body() body: { ids: string[] }) {
    const result = await this.prisma.post.updateMany({
      where: { id: { in: body.ids }, published: false },
      data: { published: true, views: { increment: 10 } },
    });
    return { updated: result.count };
  }

  @Post('publish-return')
  async publishReturn(@Body() body: { authorId: string }) {
    return await this.prisma.post.updateManyAndReturn({
      where: { authorId: body.authorId },
      data: { views: 0 },
      select: { id: true, views: true },
    });
  }

  @Delete('author/:authorId')
  async removeByAuthor(@Param('authorId') authorId: string) {
    const result = await this.prisma.post.deleteMany({ where: { authorId, OR: [{ views: { lt: 3 } }, { published: false }] } });
    return { deleted: result.count };
  }
}
