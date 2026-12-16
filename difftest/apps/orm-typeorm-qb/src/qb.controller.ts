import { Controller, Get, Param, ParseIntPipe, Query } from '@nestjs/common';
import { InjectRepository } from '@nestjs/typeorm';
import type { Repository } from 'typeorm';
import { Article } from './article.entity.js';
import { Blog } from './blog.entity.js';
import { Category } from './category.entity.js';
import { VariableEntity } from './variable.entity.js';

@Controller('qb')
export class QbController {
  constructor(
    @InjectRepository(Category) private readonly categories: Repository<Category>,
    @InjectRepository(Blog) private readonly blogs: Repository<Blog>,
    @InjectRepository(Article) private readonly articles: Repository<Article>,
    @InjectRepository(VariableEntity) private readonly variables: Repository<VariableEntity>,
  ) {}

  @Get('categories/with-blogs')
  categoriesWithBlogs(@Query('take', ParseIntPipe) take: number, @Query('skip', ParseIntPipe) skip: number) {
    return this.categories.createQueryBuilder('category').innerJoin('category.blogs', 'blog').orderBy('category.name', 'ASC').take(take).skip(skip).getMany();
  }

  @Get('blogs/paged')
  blogsPaged() {
    return this.blogs
      .createQueryBuilder('b')
      .leftJoin('b.articles', 'a', 'a.read = :read', { read: false })
      .where('a.title IS NOT NULL')
      .orderBy('b.title')
      .take(2)
      .getManyAndCount();
  }

  @Get('articles/by-category/:id')
  byCategory(@Param('id', ParseIntPipe) id: number) {
    return this.articles.createQueryBuilder('article').innerJoin('article.blog', 'blog').where('blog.categoryId = :id', { id }).orderBy('article.id').getMany();
  }

  @Get('articles/raw')
  articlesRaw() {
    return this.articles
      .createQueryBuilder('article')
      .leftJoin('article.blog', 'blog')
      .select(['article.title'])
      .addSelect('blog.title', 'blogTitle')
      .orderBy('article.id', 'ASC')
      .getRawMany();
  }

  @Get('variables/count')
  async count(@Query('scope') scope: string) {
    const total = await this.variables.createQueryBuilder('variable').getCount();
    const scoped = await this.variables.createQueryBuilder('variable').where('variable.scope = :scope', { scope }).getCount();
    return { total, scoped };
  }

  @Get('variables/max')
  max() {
    return this.variables.createQueryBuilder('variable').select('MAX(variable.id)', 'max').addSelect('COUNT(*)', 'n').getRawOne();
  }

  @Get('variables/in')
  inList(@Query('names') names: string) {
    return this.variables
      .createQueryBuilder('variable')
      .where('variable.name IN (:...names)', { names: names.split(',') })
      .orWhere('variable.id = :id', { id: 1 })
      .orderBy('variable.id', 'DESC')
      .getMany();
  }

  @Get('variables/window')
  window() {
    return this.variables
      .createQueryBuilder('variable')
      .where('variable.id > :min AND variable.id < :min + 10', { min: 1 })
      .orderBy('variable.workflowId', 'ASC', 'NULLS FIRST')
      .addOrderBy('variable.id', 'DESC')
      .limit(3)
      .offset(1)
      .getMany();
  }

  @Get('variables/selected')
  selected() {
    return this.variables.createQueryBuilder('variable').select(['variable.name']).addSelect('variable.scope', 'scopename').orderBy('scopename', 'DESC').addOrderBy('variable.name').getRawMany();
  }

  @Get('variables/partial')
  partial() {
    return this.variables.createQueryBuilder('variable').select(['variable.name', 'variable.scope']).where('variable.secretId IS NULL').orderBy('variable.name', 'DESC').getMany();
  }

  @Get('variables/cast')
  cast(@Query('name') name: string) {
    return this.variables.createQueryBuilder('variable').where('variable.name::text = :name', { name }).getRawOne();
  }

  @Get('errors/unknown-parameter')
  unknownParameter() {
    return this.variables.createQueryBuilder('variable').where('variable.name = :missing').getMany();
  }

  @Get('errors/bad-key')
  badKey() {
    return this.variables.createQueryBuilder('variable').where('variable.name = :a', { 'a-b': 1 }).getMany();
  }

  @Get('errors/bad-order')
  badOrder() {
    return this.variables.createQueryBuilder('variable').orderBy('variable.id', 'down' as never).getMany();
  }

  @Get('errors/nan-take')
  nanTake(@Query('take') take: string) {
    return this.variables.createQueryBuilder('variable').take(Number(take)).getMany();
  }
}
