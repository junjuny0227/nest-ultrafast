import { Controller, Delete, Get, Param } from '@nestjs/common';
import { InjectRepository } from '@nestjs/typeorm';
import type { Repository } from 'typeorm';
import { RunEntity } from './run.entity.js';

@Controller('runs')
export class RunsController {
  constructor(@InjectRepository(RunEntity) private readonly repository: Repository<RunEntity>) {}

  @Get('scrape-ids')
  async scrapeIds() {
    const scrapeIds = await this.repository.createQueryBuilder('run').select('DISTINCT run.scrapeId', 'scrapeId').getRawMany();
    const result: string[] = [];
    for (const { scrapeId } of scrapeIds) {
      result.push(scrapeId);
    }
    return result.sort();
  }

  @Get(':scrapeId/latest')
  latest(@Param('scrapeId') scrapeId: string) {
    return this.repository.createQueryBuilder('run').where('run.scrapeId = :scrapeId', { scrapeId }).orderBy('run.startTime', 'DESC').getOne();
  }

  @Delete('older-than/:date')
  async deleteOlderThan(@Param('date') date: string) {
    const cutoffDate = new Date(date);
    const result = await this.repository.createQueryBuilder().delete().where('startTime < :cutoffDate', { cutoffDate }).execute();
    return { deleted: result.affected || 0, raw: result.raw };
  }
}
