import { Body, Controller, Get, Logger, Post } from '@nestjs/common';

const OPTIONS = { timestamp: true };

@Controller('cats')
export class CatsController {
  private readonly logger = new Logger(CatsController.name);
  private readonly named = new Logger(this.constructor.name);
  private readonly flag = new Logger('Flag', { timestamp: Boolean(OPTIONS) });
  private readonly computed = new Logger('Computed', OPTIONS);

  @Get()
  object() {
    this.logger.log({ a: 1 });
    return 'object';
  }

  @Post()
  any(@Body() body: any) {
    this.logger.log(body);
    return 'any';
  }

  failed(error: unknown) {
    this.logger.error('failed', error);
  }

  thrown() {
    this.logger.error('failed', new Error('boom'));
  }

  levels() {
    return Logger.isLevelEnabled('debug');
  }

  value() {
    const logger = this.logger;
    return logger;
  }

  flush() {
    Logger.flush();
  }
}
