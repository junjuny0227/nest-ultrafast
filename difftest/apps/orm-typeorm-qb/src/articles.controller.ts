import { Body, Controller, Get, Param, ParseIntPipe, Post, Query } from '@nestjs/common';
import { ArticleService, type FeedItem } from './article.service.js';

@Controller('articles')
export class ArticlesController {
  constructor(private readonly articles: ArticleService) {}

  @Get()
  findPage(@Query('page', ParseIntPipe) page: number, @Query('blogId') blogId?: string, @Query('categoryId') categoryId?: string) {
    return this.articles.findPage(page, blogId, categoryId);
  }

  @Post('feed/:blogId')
  feed(@Param('blogId') blogId: string, @Body() body: { items: FeedItem[] }) {
    return this.articles.insertFeedItems(
      blogId,
      body.items.map((item) => ({ title: item.title, link: item.link, date: new Date(item.date) })),
    );
  }
}
