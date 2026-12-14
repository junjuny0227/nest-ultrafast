// The bootstrap reads its port, host and name from ConfigService, calls a provider of
// the application got with `app.get()`, and writes `Logger` lines (buffered until
// `app.listen()` initializes the app) before and after `app.listen()`; a failed start
// writes the `.catch()` handler's lines and exits with status 4.
import { Logger } from '@nestjs/common';
import { ConfigService } from '@nestjs/config';
import { NestFactory } from '@nestjs/core';
import { AppModule } from './app.module.js';
import type { Env } from './configuration.js';
import { GreetingService } from './greeting.service.js';

const logger = new Logger('Bootstrap');
const STAGE = process.env.STAGE ?? 'dev';

async function bootstrap() {
  const app = await NestFactory.create(AppModule, { bufferLogs: true });
  const config = app.get<ConfigService<Env, true>>(ConfigService);
  const greetings = app.get(GreetingService);
  const port = config.getOrThrow('app.port', { infer: true });
  const host = config.get<string>('BIND_HOST', '127.0.0.1');
  const name = config.getOrThrow('app.name', { infer: true });
  logger.log(`starting ${name} (${STAGE})`);
  logger.debug(`debug before listen, port ${port}`);
  Logger.warn(greetings.greet('bootstrap'), 'Greeter');
  console.log(`console before listen: ${greetings.count()} greeting(s), mode ${config.get('MODE') ?? 'none'}`);
  await app.listen(port, host);
  logger.log(`listening at ${await app.getUrl()} as ${name}`);
  logger.verbose(`PORT variable ${config.get<number>('PORT', 3000)}, mode ${config.get('MODE') ?? 'none'}`);
  console.log(`after listen: ${greetings.greet('listen')}`);
}

bootstrap().catch(() => {
  logger.error(`bootstrap of ${STAGE} failed`);
  Logger.fatal('exiting with 4');
  process.exit(4);
});
