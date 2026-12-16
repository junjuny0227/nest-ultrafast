import { Injectable } from '@nestjs/common';
import { InjectRepository } from '@nestjs/typeorm';
import type { Repository } from 'typeorm';
import { Article } from './article.entity.js';
import { ArticlePageDto } from './article-page.dto.js';

export interface FeedItem {
  title: string;
  link: string;
  date: Date;
}

@Injectable()
export class ArticleService {
  private readonly pageSize = 2;

  constructor(@InjectRepository(Article) private readonly articleRepository: Repository<Article>) {}

  public async findPage(page: number, blogId?: string, categoryId?: string): Promise<ArticlePageDto> {
    const query = this.articleRepository
      .createQueryBuilder('article')
      .orderBy('article.date', 'DESC')
      .addOrderBy('article.id', 'DESC')
      .skip((page - 1) * this.pageSize)
      .take(this.pageSize);

    if (blogId) {
      query.andWhere('article.blogId = :blogId', { blogId });
    }

    if (categoryId) {
      query.innerJoin('article.blog', 'blog').andWhere('blog.categoryId = :categoryId', { categoryId });
    }

    const [items, total] = await query.getManyAndCount();
    return new ArticlePageDto(items, total, page, this.pageSize);
  }

  /** Inserts feed items of a blog, silently skipping the ones that already exist. */
  public async insertFeedItems(blogId: string, items: FeedItem[]) {
    if (items.length === 0) {
      return null;
    }

    return await this.articleRepository
      .createQueryBuilder()
      .insert()
      .values(items.map((item) => ({ ...item, blogId })))
      .orIgnore()
      .execute();
  }
}
