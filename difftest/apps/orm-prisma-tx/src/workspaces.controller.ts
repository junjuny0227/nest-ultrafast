import { Body, Controller, Get, Param, ParseIntPipe, Post, Query } from '@nestjs/common';
import { PrismaService } from './prisma.service.js';
import { WorkspacesService } from './workspaces.service.js';

@Controller('workspaces')
export class WorkspacesController {
  constructor(
    private readonly workspaces: WorkspacesService,
    private readonly prisma: PrismaService,
  ) {}

  @Get()
  async list() {
    return this.prisma.organization.findMany({ orderBy: { id: 'asc' }, include: { members: { orderBy: { id: 'asc' } }, projects: { orderBy: { id: 'asc' } } } });
  }

  @Get('audit')
  async audit() {
    return this.prisma.audit.findMany({ orderBy: { id: 'asc' } });
  }

  @Post()
  create(@Body() body: { id: string; name: string; userId: string }) {
    return this.workspaces.create(body);
  }

  @Post(':id/projects')
  addProject(@Param('id') id: string, @Body() body: { id: string; name: string; keyVersion: number }) {
    return this.workspaces.addProject(id, body);
  }

  @Post(':id/transfer')
  transfer(@Param('id') id: string, @Body() body: { from: string; to: string }) {
    return this.workspaces.transfer(id, body.from, body.to);
  }

  @Post(':id/bump')
  bump(@Param('id') id: string, @Query('by', ParseIntPipe) by: number) {
    return this.workspaces.bump(id, by);
  }

  @Post(':id/slug')
  renameSlug(@Param('id') id: string, @Body() body: { slug: string }) {
    return this.workspaces.renameSlug(id, body.slug);
  }

  @Post(':id/slug-uncaught')
  renameSlugUncaught(@Param('id') id: string, @Body() body: { slug: string }) {
    return this.workspaces.renameSlugUncaught(id, body.slug);
  }

  @Post('refuse')
  refuse(@Query('reason') reason: string) {
    return this.workspaces.refuse(reason ?? '');
  }

  @Post('slow')
  slow(@Query('ms', ParseIntPipe) ms: number) {
    return this.workspaces.slow(ms);
  }

  @Post('starved')
  starved() {
    return this.workspaces.starved();
  }

  @Post('reuse')
  reuse() {
    return this.workspaces.reuse();
  }
}
