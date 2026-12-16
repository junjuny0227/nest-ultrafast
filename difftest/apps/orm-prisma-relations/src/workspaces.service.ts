import { Injectable, NotFoundException } from '@nestjs/common';
import { Role } from '@prisma/client';
import { PrismaService } from './prisma.service.js';

const ADMIN_ROLES: Role[] = ['OWNER', 'ADMIN'];

@Injectable()
export class WorkspacesService {
  constructor(private readonly prisma: PrismaService) {}

  async workspace(id: string) {
    const org = await this.prisma.organization.findUnique({
      where: { id },
      include: {
        _count: {
          select: { members: true, projects: true },
        },
      },
    });
    if (!org) throw new NotFoundException('Workspace not found');
    return org;
  }

  async members(organizationId: string, page: number, limit: number) {
    const members = await this.prisma.member.findMany({
      where: { organizationId },
      include: {
        user: {
          select: { id: true, name: true, email: true, image: true },
        },
      },
      orderBy: { createdAt: 'asc' },
      skip: (page - 1) * limit,
      take: limit,
    });
    return members.map((m) => ({ id: m.id, role: m.role, user: m.user }));
  }

  async membersByName(organizationId: string) {
    return await this.prisma.member.findMany({
      where: { organizationId },
      select: { userId: true, user: { select: { name: true, email: true } } },
      orderBy: [{ user: { name: 'asc' } }, { userId: 'asc' }],
    });
  }

  async administrators(organizationId: string) {
    return await this.prisma.member.findMany({
      where: { organizationId, role: { in: [...ADMIN_ROLES] } },
      select: { userId: true, user: { select: { image: true } } },
      orderBy: { userId: 'asc' },
    });
  }

  async project(id: string, userId: string) {
    const project = await this.prisma.project.findUnique({
      where: { id },
      select: {
        id: true,
        name: true,
        organizationId: true,
        members: {
          where: { userId },
          select: { userId: true, role: true },
        },
        organization: { select: { slug: true } },
      },
    });
    if (!project) throw new NotFoundException();
    return { ...project, access: project.members.length > 0 ? project.members[0].role : null };
  }

  async projects(organizationId: string, withMembers: boolean) {
    const include = withMembers
      ? { members: { where: { encryptedProjectKey: { not: null } }, orderBy: { createdAt: 'desc' as const } }, organization: true }
      : undefined;
    return await this.prisma.project.findMany({
      where: { organizationId },
      ...(include ? { include } : {}),
      orderBy: { id: 'asc' },
    });
  }

  async account(id: string) {
    return await this.prisma.user.findUnique({
      where: { id },
      include: {
        sessions: {
          select: { id: true, createdAt: true, expiresAt: true, userAgent: true },
          orderBy: { expiresAt: 'desc' },
          take: 2,
        },
        members: {
          include: {
            organization: { select: { id: true, name: true, slug: true } },
          },
          orderBy: { createdAt: 'asc' },
        },
        projectMembers: {
          include: {
            project: { select: { id: true, name: true, organizationId: true } },
          },
          skip: 1,
        },
      },
    });
  }

  async owned(userId: string) {
    return await this.prisma.member.findMany({
      where: { userId, role: 'OWNER' },
      include: {
        organization: {
          include: {
            members: {
              include: {
                user: { select: { id: true, name: true, email: true } },
              },
              orderBy: { id: 'asc' },
            },
          },
        },
      },
    });
  }

  async shares(requesterId: string, targetUserId: string) {
    const shared = await this.prisma.member.findFirst({
      where: {
        userId: requesterId,
        organization: { members: { some: { userId: targetUserId } } },
      },
      select: { id: true },
    });
    return { shared: shared !== null, via: shared };
  }

  async filters(kind: string) {
    if (kind === 'none') {
      return await this.prisma.organization.findMany({ where: { members: { none: { role: 'ADMIN' } } }, select: { slug: true } });
    }
    if (kind === 'every') {
      return await this.prisma.organization.findMany({ where: { projects: { every: { keyVersion: { gte: 1 } } } }, select: { slug: true }, orderBy: { slug: 'desc' } });
    }
    if (kind === 'is') {
      return await this.prisma.invitation.findMany({ where: { user: { is: { name: 'Ada' } } }, select: { id: true, email: true } });
    }
    if (kind === 'isNot') {
      return await this.prisma.invitation.findMany({ where: { user: { isNot: { name: 'Ada' } } }, select: { id: true } });
    }
    if (kind === 'nullRelation') {
      return await this.prisma.invitation.findMany({ where: { user: null }, select: { id: true, user: true } });
    }
    return await this.prisma.member.findMany({
      where: { organization: { projects: { some: { boards: { some: { isPublic: true } } } } } },
      select: { id: true },
      orderBy: { id: 'asc' },
    });
  }

  async invitations(organizationId: string) {
    return await this.prisma.invitation.findMany({
      where: { organizationId },
      include: {
        user: { select: { id: true, name: true, email: true } },
      },
      orderBy: { createdAt: 'desc' },
    });
  }

  async invitation(id: string) {
    return await this.prisma.invitation.findUnique({
      where: { id },
      include: { organization: true },
    });
  }

  async invitationBrief(id: string) {
    return await this.prisma.invitation.findUnique({
      where: { id },
      select: {
        email: true,
        role: true,
        status: true,
        expiresAt: true,
        organization: { select: { name: true } },
        user: { select: { name: true } },
      },
    });
  }

  async memberships(organizationId: string) {
    return await this.prisma.projectMember.groupBy({
      by: ['userId'],
      where: { project: { organizationId } },
      _count: { projectId: true },
      orderBy: { userId: 'asc' },
    });
  }

  async roleStats() {
    return await this.prisma.member.groupBy({
      by: ['organizationId', 'role'],
      _count: true,
      _min: { createdAt: true },
      _max: { userId: true },
      orderBy: [{ organizationId: 'asc' }, { role: 'asc' }],
    });
  }

  async pageAfter(cursor: string, take: number) {
    return await this.prisma.member.findMany({
      cursor: { id: cursor },
      skip: 1,
      take,
      orderBy: { id: 'asc' },
      select: { id: true, role: true },
    });
  }

  async distinctRoles() {
    return await this.prisma.member.findMany({
      distinct: ['role'],
      orderBy: { createdAt: 'desc' },
      select: { role: true, userId: true },
    });
  }

  async distinctPage(take: number) {
    return await this.prisma.member.findMany({
      distinct: ['organizationId'],
      orderBy: [{ organizationId: 'asc' }, { userId: 'desc' }],
      take,
    });
  }

  async counts() {
    return await this.prisma.organization.findMany({
      select: { slug: true, _count: { select: { members: { where: { role: 'MEMBER' } }, invitations: true } } },
      orderBy: { slug: 'asc' },
    });
  }

  async latestSessions() {
    return await this.prisma.user.findMany({
      select: { id: true, sessions: { take: 1, orderBy: { createdAt: 'desc' }, select: { id: true } } },
      orderBy: { id: 'asc' },
    });
  }

  async memberPages(cursor: string) {
    return await this.prisma.organization.findMany({
      select: { slug: true, members: { cursor: { id: cursor }, skip: 1, take: 2, orderBy: { id: 'asc' }, select: { id: true } } },
      orderBy: { slug: 'asc' },
    });
  }

  async roleSets() {
    return await this.prisma.organization.findMany({
      select: { slug: true, members: { distinct: ['role'], select: { role: true, user: { select: { name: true } } }, orderBy: [{ role: 'asc' }, { id: 'desc' }] } },
      orderBy: { slug: 'asc' },
    });
  }

  async sharedUsers() {
    return await this.prisma.member.findMany({
      select: { id: true, user: { select: { name: true, sessions: { take: 1, skip: 1, orderBy: { id: 'asc' }, select: { id: true } } } } },
      orderBy: { id: 'asc' },
    });
  }

  async countAll() {
    return await this.prisma.user.findMany({
      include: { _count: true },
      orderBy: { id: 'asc' },
      take: 3,
    });
  }
}
