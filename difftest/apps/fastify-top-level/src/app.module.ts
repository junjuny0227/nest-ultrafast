import { Body, Controller, Get, Injectable, Module, Post, Query } from '@nestjs/common';
import { ConfigModule, ConfigService } from '@nestjs/config';

/** What the bootstrap did, in order. */
@Injectable()
export class Notes {
  private readonly lines: string[] = [];

  add(line: string): number {
    return this.lines.push(line);
  }

  async later(line: string): Promise<number> {
    await Promise.resolve();
    return this.lines.push(line);
  }

  all(): string[] {
    return this.lines;
  }
}

@Controller()
export class AppController {
  constructor(
    private readonly notes: Notes,
    private readonly config: ConfigService,
  ) {}

  @Get('notes')
  list() {
    return this.notes.all();
  }

  @Get('echo')
  echo(@Query('name') name?: string) {
    return { name: name ?? this.config.get<string>('NAME', 'nobody') };
  }

  @Post('echo')
  body(@Body() body: Record<string, unknown>) {
    return body;
  }
}

@Module({
  imports: [ConfigModule.forRoot({ ignoreEnvFile: true })],
  controllers: [AppController],
  providers: [Notes],
})
export class AppModule {}
