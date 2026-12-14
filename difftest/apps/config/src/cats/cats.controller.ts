import { Controller, Get } from '@nestjs/common';
import { ConfigService } from '@nestjs/config';

@Controller('cats')
export class CatsController {
  constructor(private readonly config: ConfigService) {}

  @Get()
  settings() {
    return { limit: this.config.get<number>('cats.limit'), greeting: this.config.get('cats.greeting'), database: this.config.get('database.host') };
  }
}
