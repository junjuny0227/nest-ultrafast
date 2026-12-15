import { Controller, Get, Param, ParseIntPipe, Query } from '@nestjs/common';
import { InjectRepository } from '@nestjs/typeorm';
import { And, Equal, In, IsNull, LessThan, LessThanOrEqual, MoreThan, Not, Or, type Repository } from 'typeorm';
import { Author } from './author.entity.js';
import { Book } from './book.entity.js';
import { BookTag } from './book-tag.entity.js';

@Controller('edge')
export class EdgeController {
  constructor(
    @InjectRepository(Author) private readonly authors: Repository<Author>,
    @InjectRepository(Book) private readonly books: Repository<Book>,
    @InjectRepository(BookTag) private readonly tags: Repository<BookTag>,
  ) {}

  @Get('not-equal')
  notEqual() {
    return this.authors.find({ where: { name: Not('Ada'), active: Equal(true) }, order: { id: 'ASC' } });
  }

  @Get('empty-in')
  async emptyIn() {
    const none = await this.authors.findBy({ id: In([]) });
    const all = await this.authors.count({ where: { id: Not(In([])) } });
    return { none, all };
  }

  @Get('ranges')
  ranges() {
    return this.authors.find({
      where: { rank: And(MoreThan(0), LessThanOrEqual(5)), id: Or(LessThan(3), Equal(5)) },
      order: { rank: { direction: 'desc', nulls: 'last' }, id: 1 },
    });
  }

  @Get('older')
  older() {
    return this.authors.find({ where: { createdAt: LessThan(new Date('2024-02-01T00:00:00.000Z')) }, order: { createdAt: -1 } });
  }

  @Get('offset/:skip')
  offset(@Param('skip', ParseIntPipe) skip: number) {
    return this.authors.find({ order: { id: 'DESC' }, skip });
  }

  @Get('none')
  none() {
    return this.authors.find({ take: 0 });
  }

  @Get('owner/:id')
  owner(@Param('id', ParseIntPipe) id: number) {
    return this.tags.find({ where: { owner: In([id, 3]) as never }, order: { code: 'ASC' } });
  }

  @Get('by-authors')
  byAuthors() {
    return this.books.find({ where: { author: In([3, 4]) }, select: { title: true, owner: undefined } as never });
  }

  @Get('nulls')
  async nulls() {
    const emails = await this.authors.find({ select: { email: true }, where: { id: In([1, 2]) }, order: { id: 'ASC' } });
    const one = await this.authors.findOne({ select: { email: true }, where: { id: 2 } });
    return { emails, one };
  }

  @Get('counted')
  async counted() {
    const count = await this.authors.count({ where: { active: false }, order: { name: 'ASC' }, take: 1, skip: 1 });
    const exists = await this.books.exists({ where: { price: MoreThan('10') }, order: { title: 'DESC' }, take: 5 });
    return { count, exists, unordered: await this.tags.existsBy({ weight: IsNull() }) };
  }

  @Get('fail')
  async fail(@Query('kind') kind: string) {
    try {
      if (kind === 'undefined') return await this.authors.findBy({ name: undefined });
      if (kind === 'null') return await this.authors.findBy({ email: null as never });
      if (kind === 'property') return await this.authors.findBy({ nickname: 'x' } as never);
      if (kind === 'order') return await this.authors.find({ order: { nickname: 'ASC' } as never });
      if (kind === 'one') return await this.authors.findOne({});
      if (kind === 'take') return await this.authors.find({ take: Number('x') });
      return await this.authors.findOneOrFail({ where: { name: 'Nobody', rank: In([1, 2]) } });
    } catch (e) {
      if (e instanceof Error) return { name: e.name, message: e.message };
      throw e;
    }
  }
}
