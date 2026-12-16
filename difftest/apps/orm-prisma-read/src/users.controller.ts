import { Controller, Get, Param, ParseIntPipe, Query } from '@nestjs/common';
import { Role } from '@prisma/client';
import { PrismaService } from './prisma.service.js';
import { UsersService } from './users.service.js';

@Controller('users')
export class UsersController {
  constructor(
    private readonly users: UsersService,
    private readonly prisma: PrismaService,
  ) {}

  @Get()
  all() {
    return this.users.all();
  }

  @Get('count')
  async count(@Query('active') active?: string) {
    const total = await this.users.count(active === undefined ? undefined : active === 'true');
    return { total, admins: await this.prisma.adminCount() };
  }

  @Get('search')
  search(@Query('q') q: string, @Query('take') take = '10', @Query('skip') skip = '0') {
    return this.users.search(q, Number(take), Number(skip));
  }

  @Get('filtered')
  filtered() {
    return this.users.filtered();
  }

  @Get('ids')
  ids(@Query('list') list: string) {
    return this.users.ids(list.split(',').map((s) => Number(s)));
  }

  @Get('since/:date')
  since(@Param('date') date: string) {
    return this.users.since(new Date(date));
  }

  @Get('prefixed/:prefix')
  prefixed(@Param('prefix') prefix: string) {
    return this.users.prefixed(prefix);
  }

  @Get('role/:role')
  firstOfRole(@Param('role') role: string) {
    return this.users.firstOfRole(role as Role);
  }

  @Get('active/:level')
  firstActive(@Param('level', ParseIntPipe) level: number) {
    return this.users.firstActiveOrThrow(level);
  }

  @Get('email/:email')
  byEmail(@Param('email') email: string) {
    return this.users.byEmail(email);
  }

  @Get(':id')
  byId(@Param('id', ParseIntPipe) id: number) {
    return this.users.byId(id);
  }
}
