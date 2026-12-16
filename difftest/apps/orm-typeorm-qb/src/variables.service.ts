import { ConflictException, Injectable } from '@nestjs/common';
import { InjectRepository } from '@nestjs/typeorm';
import type { Repository } from 'typeorm';
import { VariableEntity } from './variable.entity.js';

@Injectable()
export class VariablesService {
  constructor(@InjectRepository(VariableEntity) private readonly variableRepository: Repository<VariableEntity>) {}

  async getAll(scope?: string, workflowId?: string) {
    const query = this.variableRepository.createQueryBuilder('variable');

    if (scope) {
      query.andWhere('variable.scope = :scope', { scope });
    }

    if (workflowId) {
      query.andWhere('variable.workflowId = :workflowId', { workflowId });
    }

    const variables = await query.getMany();
    return variables.map((v) => ({ id: v.id, name: v.name, scope: v.scope, linked: v.secretId !== null }));
  }

  async create(data: { name: string; scope: string; workflowId?: string }) {
    const query = this.variableRepository.createQueryBuilder('variable').where('variable.name = :name', { name: data.name });

    if (data.scope === 'global') {
      query.andWhere('variable.scope = :scope', { scope: 'global' });
    } else {
      query.andWhere('variable.scope = :scope AND variable.workflowId = :workflowId', {
        scope: 'workflow',
        workflowId: data.workflowId,
      });
    }

    const existing = await query.getOne();
    if (existing) {
      throw new ConflictException(`Variable "${data.name}" already exists in this scope`);
    }
    return await this.variableRepository.save(this.variableRepository.create({ name: data.name, scope: data.scope, workflowId: data.workflowId ?? null }));
  }

  async secretLinks() {
    const allVariables = await this.variableRepository
      .createQueryBuilder('v')
      .select(['v.secretId', 'v.workflowId'])
      .where('v.secretId IS NOT NULL')
      .getRawMany();
    const links = new Map<string, string[]>();
    for (const v of allVariables) {
      if (!links.has(v.v_secretId)) {
        links.set(v.v_secretId, []);
      }
      links.get(v.v_secretId)!.push(v.v_workflowId);
    }
    return Object.fromEntries(links);
  }
}
