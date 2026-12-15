import { Controller, Get, NotFoundException, Param, ParseIntPipe, Query } from '@nestjs/common';
import { InjectRepository } from '@nestjs/typeorm';
import { ILike, LessThan, Like, MoreThanOrEqual, type Repository } from 'typeorm';
import { Author } from './author.entity.js';

@Controller('authors')
export class AuthorsController {
  constructor(@InjectRepository(Author) private readonly authors: Repository<Author>) {}

  @Get()
  all() {
    return this.authors.find();
  }

  @Get('ordered')
  ordered() {
    return this.authors.find({ order: { rank: 'DESC', name: 'ASC' } });
  }

  @Get('page')
  page(@Query('skip', ParseIntPipe) skip: number, @Query('take', ParseIntPipe) take: number) {
    return this.authors.find({ order: { id: 'ASC' }, skip, take });
  }

  @Get('names')
  names() {
    return this.authors.find({ select: { id: true, name: true }, where: { active: true }, order: { name: 'DESC' } });
  }

  @Get('active')
  active() {
    return this.authors.findBy({ active: true });
  }

  @Get('either')
  either() {
    return this.authors.find({ where: [{ rank: MoreThanOrEqual(5) }, { email: Like('%@b.%') }], order: { id: 'ASC' } });
  }

  @Get('search')
  search(@Query('q') q: string) {
    return this.authors.find({ where: { name: ILike(`%${q}%`), rank: LessThan(100) } });
  }

  @Get('count')
  async count() {
    const all = await this.authors.count();
    const active = await this.authors.countBy({ active: true });
    const ranked = await this.authors.count({ where: { rank: MoreThanOrEqual(1) } });
    return { all, active, ranked };
  }

  @Get('exists/:name')
  async exists(@Param('name') name: string) {
    return { exists: await this.authors.existsBy({ name }), any: await this.authors.exists({ where: { name, active: true } }) };
  }

  @Get(':id')
  async one(@Param('id', ParseIntPipe) id: number) {
    const author = await this.authors.findOneBy({ id });
    if (!author) throw new NotFoundException(`author ${id}`);
    return author;
  }

  @Get(':id/strict')
  strict(@Param('id', ParseIntPipe) id: number) {
    return this.authors.findOneByOrFail({ id });
  }

  @Get(':id/first')
  first(@Param('id', ParseIntPipe) id: number) {
    return this.authors.findOne({ where: { id }, select: { name: true, email: true } });
  }
}
