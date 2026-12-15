import { Injectable } from '@nestjs/common';
import { InjectRepository } from '@nestjs/typeorm';
import { In, IsNull, Not, type Repository } from 'typeorm';
import { BookTag } from './book-tag.entity.js';

@Injectable()
export class TagsService {
  constructor(@InjectRepository(BookTag) private readonly tags: Repository<BookTag>) {}

  all() {
    return this.tags.find();
  }

  some(codes: string[]) {
    return this.tags.find({ where: { code: In(codes) }, order: { code: 'DESC' } });
  }

  unowned() {
    return this.tags.findBy({ owner: IsNull() });
  }

  weighted() {
    return this.tags.find({ where: { weight: Not(IsNull()) }, order: { weight: 'ASC', code: 'ASC' } });
  }

  async one(code: string) {
    const tag = await this.tags.findOneBy({ code });
    return { found: tag !== null, tag };
  }
}
