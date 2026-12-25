import { Injectable } from '@nestjs/common';
import { Prisma } from '@prisma/client';
import { PrismaService } from './prisma.service.js';

/**
 * Methods started together with `Promise.all` that share one connection: Node sends their
 * statements in the order the methods were called, and each continues in the order the
 * replies arrive, so the ids the sequence gives out are the same on every run.
 */
@Injectable()
export class AuditsService {
  constructor(private readonly prisma: PrismaService) {}

  private async pair(client: Prisma.TransactionClient, name: string): Promise<number[]> {
    const first = await client.audit.create({ data: { message: `${name} first` }, select: { id: true } });
    const second = await client.audit.create({ data: { message: `${name} second` }, select: { id: true } });
    return [first.id, second.id];
  }

  private async pooled(name: string): Promise<number[]> {
    const first = await this.prisma.audit.create({ data: { message: `${name} first` }, select: { id: true } });
    const second = await this.prisma.audit.create({ data: { message: `${name} second` }, select: { id: true } });
    return [first.id, second.id];
  }

  private names(n: number): string[] {
    const names: string[] = [];
    for (let i = 0; i < n; i++) names.push(`m${i}`);
    return names;
  }

  inTransaction(n: number) {
    return this.prisma.$transaction(async (tx) => Promise.all(this.names(n).map((name) => this.pair(tx, name))));
  }

  async onPool(n: number) {
    return Promise.all(this.names(n).map((name) => this.pooled(name)));
  }

  private async one(name: string): Promise<number[]> {
    return this.prisma.$transaction(async (tx) => this.pair(tx, name));
  }

  async transactions(n: number) {
    return Promise.all(this.names(n).map((name) => this.one(name)));
  }
}
