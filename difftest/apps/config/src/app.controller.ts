import { Controller, Get, Param } from '@nestjs/common';
import { ConfigService } from '@nestjs/config';
import { AppService } from './app.service.js';

@Controller()
export class AppController {
  constructor(
    private readonly app: AppService,
    private readonly config: ConfigService,
  ) {}

  @Get()
  hello(): string {
    return this.app.greeting();
  }

  @Get('direct')
  direct() {
    return this.app.direct();
  }

  @Get('get/:key')
  get(@Param('key') key: string) {
    return { value: this.config.get(key) };
  }

  @Get('typeof/:key')
  kind(@Param('key') key: string) {
    const value = this.config.get(key);
    return { value: value === undefined ? 'undefined' : value === null ? 'null' : String(value) };
  }

  @Get('default/:key')
  withDefault(@Param('key') key: string) {
    return { value: this.config.get(key, 'fallback') };
  }

  @Get('infer/:key')
  infer(@Param('key') key: string) {
    return { value: this.config.get(key, { infer: true }) };
  }

  @Get('throw/:key')
  orThrow(@Param('key') key: string) {
    return { value: this.config.getOrThrow(key) };
  }

  @Get('throw-default/:key')
  orThrowDefault(@Param('key') key: string) {
    return { value: this.config.getOrThrow(key, 'fallback') };
  }

  @Get('database')
  database() {
    return this.config.get('database');
  }
}
