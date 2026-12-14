import { Controller, Get, Inject, Param } from '@nestjs/common';
import { ConfigService } from '@nestjs/config';

@Controller()
export class AppController {
  constructor(
    private readonly config: ConfigService,
    @Inject('SETTINGS') private readonly settings: { region: string; debug: boolean },
  ) {}

  @Get('get/:key')
  get(@Param('key') key: string) {
    return { value: this.config.get(key) };
  }

  @Get('throw/:key')
  orThrow(@Param('key') key: string) {
    return { value: this.config.getOrThrow(key) };
  }

  @Get('env/:key')
  env(@Param('key') key: string) {
    return { shared: process.env.SHARED, fromFile: process.env.FROM_FILE, region: process.env['REGION'], key };
  }

  @Get('settings')
  read() {
    return this.settings;
  }
}
