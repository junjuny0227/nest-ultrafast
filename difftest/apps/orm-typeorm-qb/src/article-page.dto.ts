import type { Article } from './article.entity.js';

export class ArticlePageDto {
  readonly items: Article[];
  readonly total: number;
  readonly page: number;
  readonly pages: number;

  constructor(items: Article[], total: number, page: number, pageSize: number) {
    this.items = items;
    this.total = total;
    this.page = page;
    this.pages = Math.ceil(total / pageSize);
  }
}
