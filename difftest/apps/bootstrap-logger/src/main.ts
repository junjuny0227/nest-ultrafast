// The logger forms of a bootstrap, each line compared with real Nest by
// difftest/startup.mjs: the `logger` option with log levels, `new Logger(context)` and
// `new Logger()` in the bootstrap, the static `Logger` methods, several arguments (a
// last string is the context), numbers and booleans, `app.useLogger()` with levels,
// with a `Logger` and with `false`, after `app.listen()` too. The port is the string
// `ConfigService` reads from the environment (`app.get(ConfigService).get('PORT')`).
import { Logger } from '@nestjs/common';
import { ConfigService } from '@nestjs/config';
import { NestFactory } from '@nestjs/core';
import { AppModule } from './app.module';

const CONTEXT = 'Boot';

const bootstrap = async () => {
  const app = await NestFactory.create(AppModule, { logger: ['error', 'warn', 'log'] });
  const logger = new Logger(CONTEXT);
  logger.debug('hidden: debug is not enabled');
  logger.log('visible log');
  logger.log('two', 'messages');
  logger.warn(42);
  logger.log(true, 7);
  logger.error('an error without a stack');
  logger.error('an error', 'with details that are no stack');
  logger.fatal('fatal of a Logger with a context');
  Logger.log('static with a context', 'StaticCtx');
  Logger.log('static without a context');
  Logger.error('static error');
  Logger.error('static error', 'ErrCtx');
  app.useLogger(['debug', 'error']);
  logger.debug('now debug prints');
  logger.log('hidden: log is below error and not listed');
  app.useLogger(['log', 'warn', 'error', 'verbose']);
  app.useLogger(new Logger('Override'));
  Logger.warn('static through the override');
  Logger.log('static with its own context through the override', 'Mine');
  logger.log('still its own context');
  const quiet = new Logger();
  quiet.log('a logger without a context');
  quiet.error('an error of a logger without a context');
  logger.verbose('verbose is listed');
  await app.listen(app.get(ConfigService).get('PORT') as string);
  logger.log(`Application is running on: ${await app.getUrl()}`);
  app.useLogger(false);
  logger.error('hidden: every logger is off');
  Logger.warn('hidden: the static one too');
  console.log('console still prints');
  app.useLogger(new Logger());
  Logger.log('back on, without a context');
};

void bootstrap();
