import { ForbiddenException, Injectable } from '@nestjs/common';
import { Prisma } from '@prisma/client';

/** Rules read inside the transaction whose writes they guard (canvhq's InstanceLimitsService). */
@Injectable()
export class LimitsService {
  private readonly ownedLimit: number = 2;

  async checkWorkspaceLimit(tx: Prisma.TransactionClient, userId: string): Promise<void> {
    const owned = await tx.member.count({ where: { userId, role: 'owner' } });
    if (owned >= this.ownedLimit) {
      throw new ForbiddenException({
        code: 'LIMIT_REACHED',
        limit: 'workspaces',
        message: `This instance allows ${this.ownedLimit} workspace${this.ownedLimit === 1 ? '' : 's'} per account.`,
      });
    }
  }

  async audit(tx: Prisma.TransactionClient, message: string): Promise<number> {
    const row = await tx.audit.create({ data: { message }, select: { id: true } });
    return row.id;
  }
}
