import { Injectable } from '@nestjs/common';
import { Role } from '@prisma/client';
import { PrismaService } from './prisma.service.js';

@Injectable()
export class UsersService {
  constructor(private readonly prisma: PrismaService) {}

  async all() {
    return await this.prisma.user.findMany({ orderBy: { id: 'asc' } });
  }

  async byId(id: number) {
    const user = await this.prisma.user.findUnique({ where: { id } });
    return { found: user !== null, user };
  }

  async byEmail(email: string) {
    return await this.prisma.user.findUniqueOrThrow({ where: { email }, select: { id: true, email: true, role: true } });
  }

  async search(q: string, take: number, skip: number) {
    return await this.prisma.user.findMany({
      where: { name: { contains: q, mode: 'insensitive' } },
      select: { name: true, id: true, score: true },
      orderBy: [{ name: 'asc' }, { id: 'desc' }],
      take,
      skip,
    });
  }

  async firstOfRole(role: Role) {
    return await this.prisma.user.findFirst({ where: { role }, orderBy: { score: 'desc' } });
  }

  async firstActiveOrThrow(minLevel: number) {
    return await this.prisma.user.findFirstOrThrow({ where: { active: true, level: { gte: minLevel } }, orderBy: { level: 'asc' } });
  }

  async count(active: boolean | undefined) {
    return await this.prisma.user.count({ where: { active } });
  }

  async filtered() {
    const since = new Date('2024-01-01T00:00:00.000Z');
    return await this.prisma.user.findMany({
      where: {
        OR: [{ score: { gt: 5, lte: 9.5 } }, { createdAt: { lt: since } }],
        NOT: { email: { endsWith: '@example.org' } },
        AND: [{ id: { notIn: [5] } }, { name: { not: null } }],
      },
      select: { id: true, email: true, createdAt: true, profile: true },
      orderBy: { createdAt: 'desc' },
    });
  }

  async ids(list: number[]) {
    return await this.prisma.user.findMany({ where: { id: { in: list } }, select: { id: true, level: true, active: true } });
  }

  async since(date: Date) {
    return await this.prisma.user.findMany({ where: { createdAt: { gte: date } }, select: { email: true, createdAt: true }, orderBy: { createdAt: 'asc' } });
  }

  async prefixed(prefix: string) {
    return await this.prisma.user.findMany({ where: { email: { startsWith: prefix }, name: { equals: 'EVE', mode: 'insensitive' } } });
  }
}
