import { Body, Controller, Delete, Get, Param, Post, Put } from '@nestjs/common';
import { PrismaService } from './prisma.service.js';

@Controller('files')
export class FilesController {
  constructor(private readonly prisma: PrismaService) {}

  @Put(':board/:file')
  async put(@Param('board') boardId: string, @Param('file') fileId: string, @Body() body: { keyVersion: number; size: number }) {
    await this.prisma.boardFile.upsert({
      where: { boardId_fileId: { boardId, fileId } },
      create: { boardId, fileId, keyVersion: body.keyVersion, size: body.size },
      update: { keyVersion: body.keyVersion, size: body.size },
    });
    return await this.prisma.boardFile.findMany({ where: { boardId }, orderBy: { fileId: 'asc' } });
  }

  @Post('bulk')
  async bulk(@Body() body: { files: { boardId: string; fileId: string; keyVersion: number; size: number }[] }) {
    const created = await this.prisma.boardFile.createMany({ data: body.files, skipDuplicates: true });
    return { created: created.count };
  }

  @Post('bulk-return')
  async bulkReturn(@Body() body: { files: { boardId: string; fileId: string; keyVersion: number; size: number }[] }) {
    return await this.prisma.boardFile.createManyAndReturn({ data: body.files, select: { fileId: true, size: true } });
  }

  @Delete(':board')
  async clear(@Param('board') boardId: string) {
    const result = await this.prisma.boardFile.deleteMany({ where: { boardId } });
    return { deleted: result.count };
  }

  @Get(':board')
  async list(@Param('board') boardId: string) {
    return await this.prisma.boardFile.findMany({ where: { boardId }, orderBy: { fileId: 'asc' } });
  }
}
