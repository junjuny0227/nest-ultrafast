import { BadRequestException, ConflictException, Injectable, NotFoundException } from '@nestjs/common';
import { Prisma } from '@prisma/client';
import { LimitsService } from './limits.service.js';
import { PrismaService } from './prisma.service.js';

@Injectable()
export class WorkspacesService {
  constructor(
    private readonly prisma: PrismaService,
    private readonly limits: LimitsService,
  ) {}

  private slugBase(name: string): string {
    return name.trim().toLowerCase().split(' ').join('-');
  }

  private async uniqueSlug(tx: Prisma.TransactionClient, base: string): Promise<string> {
    let slug = base;
    for (let n = 2; ; n++) {
      const taken = await tx.organization.findUnique({ where: { slug }, select: { id: true } });
      if (!taken) return slug;
      slug = `${base}-${n}`;
    }
  }

  /** A workspace and its owner, after the limit check, in one transaction. */
  async create(data: { id: string; name: string; userId: string }) {
    const base = this.slugBase(data.name);
    return this.prisma.$transaction(async (tx) => {
      await this.limits.checkWorkspaceLimit(tx, data.userId);
      const slug = await this.uniqueSlug(tx, base);
      const organization = await tx.organization.create({
        data: { id: data.id, name: data.name.trim(), slug },
        select: { id: true, slug: true, name: true, keyVersion: true },
      });
      await tx.member.create({ data: { id: `${data.id}-owner`, organizationId: organization.id, userId: data.userId, role: 'owner' } });
      const audit = await this.limits.audit(tx, `created ${organization.slug}`);
      return { ...organization, audit };
    });
  }

  /** A project under the workspace's current key version (a shared lock first, as canvhq). */
  async addProject(organizationId: string, body: { id: string; name: string; keyVersion: number }) {
    const result = await this.prisma.$transaction(
      async (tx) => {
        await tx.$queryRaw`SELECT id FROM organization WHERE id = ${organizationId} FOR SHARE`;
        const organization = await tx.organization.findUniqueOrThrow({ where: { id: organizationId }, select: { keyVersion: true } });
        if (body.keyVersion !== organization.keyVersion) {
          throw new ConflictException({ code: 'STALE_KEY_VERSION', message: 'The workspace key changed.', current: organization.keyVersion });
        }
        return tx.project.create({
          data: { id: body.id, name: body.name, organization: { connect: { id: organizationId } } },
          include: { organization: { select: { slug: true } } },
        });
      },
      { isolationLevel: 'Serializable', timeout: 10000 },
    );
    return { project: result, at: 'done' };
  }

  /** The only way an owner changes: demote, then promote (canvhq's transferOwnership). */
  async transferOwnership(tx: Prisma.TransactionClient, organizationId: string, fromUserId: string, toMemberId: string) {
    const from = await tx.member.findUnique({
      where: { organizationId_userId: { organizationId, userId: fromUserId } },
      select: { id: true, role: true },
    });
    if (!from || from.role !== 'owner') {
      throw new BadRequestException('Only the workspace owner can transfer ownership');
    }
    await tx.member.update({ where: { id: from.id }, data: { role: 'admin' } });
    const target = await tx.member.findUnique({ where: { id: toMemberId } });
    if (!target || target.organizationId !== organizationId) {
      throw new NotFoundException('Member not found in this workspace');
    }
    await tx.member.update({ where: { id: target.id }, data: { role: 'owner' } });
    return tx.member.findUniqueOrThrow({ where: { id: target.id }, select: { id: true, userId: true, role: true } });
  }

  transfer(organizationId: string, fromUserId: string, toMemberId: string) {
    return this.prisma.$transaction((tx) => this.transferOwnership(tx, organizationId, fromUserId, toMemberId));
  }

  /** Bumps every project's revision with raw SQL, then reads them back, all in one transaction. */
  async bump(organizationId: string, by: number) {
    const ids = await this.prisma.$transaction(async (tx) => {
      const changed = await tx.$executeRaw`UPDATE project SET revision = revision + ${by} WHERE organization_id = ${organizationId}`;
      const rows = await tx.$queryRawUnsafe<Array<{ id: string; revision: number }>>('SELECT id, revision FROM project WHERE organization_id = $1 ORDER BY id', organizationId);
      await tx.audit.createMany({ data: rows.map((row) => ({ message: `bumped ${row.id} to ${row.revision}` })) });
      return { changed, rows };
    }, { isolationLevel: 'ReadCommitted' });
    return ids;
  }

  /** A Prisma error inside: the transaction rolls back and the error reaches the caller. */
  async renameSlug(organizationId: string, slug: string) {
    try {
      return await this.prisma.$transaction(async (tx) => {
        await tx.audit.create({ data: { message: `rename ${organizationId}` } });
        return await tx.organization.update({ where: { id: organizationId }, data: { slug }, select: { id: true, slug: true } });
      });
    } catch (e) {
      if (e instanceof Prisma.PrismaClientKnownRequestError) {
        return { failed: e.code, meta: e.meta, name: e.name };
      }
      throw e;
    }
  }

  /** The same error left uncaught: Nest answers 500. */
  async renameSlugUncaught(organizationId: string, slug: string) {
    return this.prisma.$transaction(async (tx) => {
      await tx.audit.create({ data: { message: `rename ${organizationId}` } });
      return tx.organization.update({ where: { id: organizationId }, data: { slug }, select: { id: true, slug: true } });
    });
  }

  /** A callback that throws before it awaits anything (not async). */
  refuse(reason: string) {
    return this.prisma.$transaction((tx) => {
      if (reason.length > 0) {
        throw new BadRequestException({ reason, kind: 'synchronous' });
      }
      return tx.audit.count();
    });
  }

  /** A transaction that outlives its timeout: ROLLBACK, then P2028 for the next query and the commit. */
  async slow(ms: number) {
    try {
      return await this.prisma.$transaction(
        async (tx) => {
          await tx.audit.create({ data: { message: 'slow start' } });
          await new Promise((resolve) => setTimeout(resolve, ms));
          try {
            await tx.audit.create({ data: { message: 'slow end' } });
            return { late: false };
          } catch (e) {
            if (e instanceof Prisma.PrismaClientKnownRequestError) {
              return { late: true, code: e.code, name: e.name, clientVersion: e.clientVersion };
            }
            throw e;
          }
        },
        { timeout: 300 },
      );
    } catch (e) {
      if (e instanceof Prisma.PrismaClientKnownRequestError) {
        return { committed: false, code: e.code, name: e.name };
      }
      throw e;
    }
  }

  /** A second transaction that waits for the pool's one connection longer than its maxWait. */
  async starved() {
    return this.prisma.$transaction(async (tx) => {
      const before = await tx.audit.count();
      let inner = 'started';
      try {
        await this.prisma.$transaction(async (other) => other.audit.count(), { maxWait: 200 });
      } catch (e) {
        if (e instanceof Prisma.PrismaClientKnownRequestError) {
          inner = `${e.code} ${JSON.stringify(e.meta)}`;
        } else {
          throw e;
        }
      }
      await tx.audit.create({ data: { message: `starved: ${inner}` } });
      return { before, inner };
    });
  }

  /** The client of a finished transaction used again. */
  async reuse() {
    const leaked = await this.prisma.$transaction(async (tx) => {
      await tx.audit.count();
      return { tx };
    });
    const errors: unknown[] = [];
    try {
      await leaked.tx.audit.count();
    } catch (e) {
      if (!(e instanceof Prisma.PrismaClientKnownRequestError)) throw e;
      errors.push({ code: e.code, meta: e.meta });
    }
    try {
      await leaked.tx.$queryRaw`SELECT 1 AS one`;
    } catch (e) {
      if (!(e instanceof Prisma.PrismaClientKnownRequestError)) throw e;
      errors.push({ code: e.code, meta: e.meta });
    }
    return errors;
  }
}
