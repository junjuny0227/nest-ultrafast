import { BadRequestException, Body, Controller, Get, Logger, Post, Query } from '@nestjs/common';
import { CatsService } from './cats.service';

const CONTEXT = 'ConstContext';

@Controller('logs')
export class LogsController {
  private readonly logger = new Logger(LogsController.name);
  private readonly plain = new Logger();
  private readonly fromConst = new Logger(CONTEXT);
  private readonly empty = new Logger('');
  private readonly untimed = new Logger('Untimed', { timestamp: false });

  constructor(private readonly cats: CatsService) {}

  @Get('levels')
  levels() {
    this.logger.log('a log line');
    this.logger.error('an error line');
    this.logger.warn('a warn line');
    this.logger.debug('a debug line');
    this.logger.verbose('a verbose line');
    this.logger.fatal('a fatal line');
    return { ok: true };
  }

  @Get('contexts')
  contexts() {
    this.logger.log('with another context', 'Override');
    this.logger.warn('two', 'messages');
    this.logger.log('two messages', 'and a context', 'Ctx2');
    this.logger.error('an error', 'with details that are no stack');
    this.logger.error('an error', 'with details', 'ErrCtx');
    this.logger.fatal('a fatal', 'FatalCtx');
    this.plain.log('a logger without a context');
    this.plain.error('an error of a logger without a context');
    this.plain.warn('its own context', 'PlainCtx');
    this.fromConst.log('the context of a const');
    this.empty.log('an empty context is none');
    this.empty.log('so a last string is one', 'EmptyCtx');
    this.untimed.log('timestamp: false');
    Logger.log('static with a context', 'StaticCtx');
    Logger.warn('static without a context');
    Logger.error('static error');
    Logger.error('static error', 'ErrCtx');
    Logger.debug('static debug', 'DebugCtx');
    return 'contexts';
  }

  @Get('values')
  values(@Query('n') n: string) {
    const count = Number(n);
    this.logger.log(count);
    this.logger.log(count * 2, 'Doubled');
    this.logger.log(true, false);
    this.logger.warn(null);
    this.logger.debug(undefined);
    this.logger.verbose(-0);
    this.logger.log(0.1 + 0.2);
    this.logger.log(1e21);
    this.logger.log(`n is ${n}, count is ${count}`);
    this.logger.log(n === undefined ? 'no n' : n);
    this.logger.log('a message\nover two lines');
    this.logger.error('an error', 'Error: boom\n    at handler (/app/logs.controller.ts:1:2)');
    return { count };
  }

  @Get('timestamp')
  timestamp() {
    this.cats.timedLines();
    this.logger.log('after the timed lines');
    this.cats.timedLines();
    return 'timed';
  }

  @Post('cats')
  add(@Body('name') name: string) {
    if (!name) {
      this.logger.warn('a cat without a name');
      throw new BadRequestException('name is required');
    }
    return { cats: this.cats.add(name) };
  }
}
