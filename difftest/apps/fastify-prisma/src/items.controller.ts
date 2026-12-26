import { Body, Controller, Delete, Get, HttpCode, Param, ParseIntPipe, Post, Put, Query } from '@nestjs/common';
import { PrismaService } from './prisma.service.js';

/** What Fastify gives a handler (the body, `params` and the query string) handed on to the client as it is. */
@Controller('items')
export class ItemsController {
  constructor(private readonly prisma: PrismaService) {}

  @Get()
  async all(@Query('name') name?: string) {
    return await this.prisma.item.findMany({ where: { name }, orderBy: { id: 'asc' } });
  }

  @Get('where')
  async where(@Query() query: any) {
    return await this.prisma.item.findMany({ where: query, orderBy: { id: 'asc' } });
  }

  @Get(':id')
  async one(@Param('id', ParseIntPipe) id: number) {
    return await this.prisma.item.findUniqueOrThrow({ where: { id } });
  }

  @Get('params/:slug')
  async params(@Param() params: any) {
    return await this.prisma.item.findUnique({ where: params });
  }

  @Post()
  async create(@Body() body: any) {
    return await this.prisma.item.create({ data: body });
  }

  @Put(':id')
  async update(@Param('id', ParseIntPipe) id: number, @Body() body: any) {
    return await this.prisma.item.update({ where: { id }, data: body });
  }

  @HttpCode(204)
  @Delete(':id')
  async remove(@Param('id', ParseIntPipe) id: number) {
    await this.prisma.item.delete({ where: { id } });
  }
}
