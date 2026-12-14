// `logger: false`: no logger line prints until `app.useLogger()` gives a logger again;
// `app.useLogger(levels)` alone does not. The `.catch()` handler's static `Logger`
// line prints only once a logger is back. A `Logger` of the entry file without a
// context, and the buffer of `bufferLogs: true`, which `app.useLogger()` leaves alone
// and `app.flushLogs()` empties. The port: `configService.get<number>('PORT') || 3000`
// of `app.get(ConfigService<Env>)`.
import { Logger } from '@nestjs/common';
import { ConfigService } from '@nestjs/config';
import { NestFactory } from '@nestjs/core';
import { AppModule } from './app.module';

type Env = { PORT?: number };

const logger = new Logger();
const named = new Logger('Quiet');

async function bootstrap() {
  const app = await NestFactory.create(AppModule, { logger: false, bufferLogs: true });
  logger.log('buffered while the logger is off');
  named.warn('buffered too');
  console.log('console before useLogger');
  app.useLogger(['log']);
  named.log('still off: levels are no logger');
  app.useLogger(named);
  named.log('on again, through the named logger');
  named.debug('hidden: only log and higher');
  logger.error('error without a context');
  Logger.log('static through the named logger');
  app.flushLogs();
  const configService = app.get(ConfigService<Env>);
  const port = configService.get<number>('PORT') || 3000;
  await app.listen(port);
  named.log('after listen');
}

bootstrap().catch(() => {
  Logger.error('the start failed');
  named.fatal('exit 2');
  process.exit(2);
});
