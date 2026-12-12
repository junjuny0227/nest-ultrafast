import { Body, Controller, Get, HttpCode, Inject, Optional, Param, Post } from '@nestjs/common';
import { ClockService } from './core/clock.service';
import { GreetingService } from './greeting.service';
import { LoggerService } from './logger/logger.service';
import { APP_NAME, type AppConfig, CONFIG, EVENTS, PREFIX } from './tokens';

@Controller()
export class AppController {
  @Inject('CONFIG_ALIAS')
  private readonly aliasConfig: AppConfig;

  @Optional()
  @Inject('NOT_PROVIDED')
  private readonly absent: string | undefined;

  constructor(
    @Inject(CONFIG) private readonly config: AppConfig,
    @Inject(PREFIX) private readonly prefix: string,
    @Inject('ANSWER') private readonly answer: number,
    @Inject('SUMMARY') private readonly summary: object,
    private readonly logger: LoggerService,
    @Inject('LOGGER_ALIAS') private readonly alias: LoggerService,
    @Optional() @Inject('NOT_PROVIDED') private readonly fallback: string | undefined,
    @Optional() private readonly greeting: GreetingService,
    @Inject(APP_NAME) private readonly appName: string,
    @Inject(EVENTS) private readonly events: string[],
    private readonly clock: ClockService,
  ) {}

  @Get('events')
  getEvents() {
    return this.events;
  }

  @Get('config')
  getConfig() {
    return this.config;
  }

  @Get('config/alias')
  sameConfig() {
    return { same: this.aliasConfig === this.config, env: this.aliasConfig.env };
  }

  @Post('config/retries')
  @HttpCode(200)
  retry() {
    this.config.retries++;
    return this.config;
  }

  @Get('config/tags')
  tags() {
    return this.config.tags;
  }

  @Post('config/tags')
  addTag(@Body('tag') tag: string) {
    this.config.tags.push(tag);
    return { count: this.config.tags.length };
  }

  @Get('summary')
  getSummary() {
    return this.summary;
  }

  @Get('prefix')
  getPrefix() {
    return this.prefix;
  }

  @Get('prefix/:name')
  prefixed(@Param('name') name: string) {
    return `${this.prefix}${name}`;
  }

  @Get('answer')
  getAnswer() {
    return this.answer;
  }

  @Get('answer/double')
  double() {
    return { double: this.answer * 2 };
  }

  @Get('app-name')
  getAppName() {
    return { name: this.appName };
  }

  @Get('optional')
  optional() {
    return { fallback: this.fallback ?? 'none', absent: this.absent === undefined };
  }

  @Get('greeting/:name')
  greet(@Param('name') name: string) {
    return this.greeting.greet(name);
  }

  @Get('log/:message')
  log(@Param('message') message: string) {
    return this.logger.log(message);
  }

  @Post('log')
  logBody(@Body('message') message: string) {
    return { line: this.alias.log(message), count: this.alias.count() };
  }

  @Get('log-count')
  logCount() {
    return { logger: this.logger.count(), alias: this.alias.count() };
  }

  @Get('log-all')
  logAll() {
    return this.alias.all();
  }

  @Get('log-warn')
  logWarn() {
    return this.logger.warn('careful');
  }

  @Get('clock')
  tick() {
    return { tick: this.clock.tick() };
  }
}
