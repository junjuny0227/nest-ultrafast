import { Controller, Get, Param, ParseIntPipe } from '@nestjs/common';
import { PrismaService } from './prisma.service.js';

@Controller('ledger')
export class LedgerController {
  constructor(private readonly prisma: PrismaService) {}

  @Get('amounts')
  async amounts() {
    return await this.prisma.ledger.findMany({ select: { id: true, amount: true, rate: true }, orderBy: { id: 'asc' } });
  }

  @Get('payloads')
  async payloads() {
    return await this.prisma.ledger.findMany({ select: { id: true, payload: true }, orderBy: { id: 'asc' } });
  }

  @Get('totals')
  async totals() {
    return await this.prisma.ledger.findMany({ select: { id: true, total: true } });
  }

  @Get('labels')
  async labels() {
    return await this.prisma.ledger.findMany({ select: { label: true }, where: { amount: { gt: 1 } }, orderBy: { amount: 'desc' } });
  }

  @Get(':id')
  async one(@Param('id', ParseIntPipe) id: number) {
    return await this.prisma.ledger.findUnique({ where: { id }, omit: { total: true, serial: true } });
  }
}
