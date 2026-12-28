import { Body, Controller, Get, Injectable, Module, Post } from '@nestjs/common';
import { ChatGateway } from './chat.gateway.js';
import { NewsGateway } from './news.gateway.js';
import { PresenceGateway } from './presence.gateway.js';

@Injectable()
export class NewsService {
  constructor(
    private readonly news: NewsGateway,
    private readonly chat: ChatGateway,
  ) {}

  publish(title: string): number {
    this.news.publish({ title, breaking: title.endsWith('!') });
    // As many applications do it, through the gateway's own property.
    this.chat.server.to('lobby').emit('news', title);
    return this.news.count();
  }
}

@Controller('news')
export class NewsController {
  constructor(private readonly service: NewsService) {}

  @Get()
  count(): string {
    return 'news';
  }

  @Post()
  publish(@Body() body: { title: string }): { published: number } {
    return { published: this.service.publish(body.title) };
  }
}

@Module({
  controllers: [NewsController],
  providers: [ChatGateway, PresenceGateway, NewsGateway, NewsService],
})
export class AppModule {}
