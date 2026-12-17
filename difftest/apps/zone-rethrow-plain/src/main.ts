// Nest's ExceptionsZone with `abortOnError: false`, no `bufferLogs` and no `.catch()`
// handler (Node's unhandled rejection).
// difftest/startup.mjs compares what it prints and its exit status with real Nest when a
// provider's constructor or factory throws in `NestFactory.create()`, and when a method
// of the application throws (`app.set('trust proxy', ...)`, `app.useBodyParser()`); and
// when a throw happens outside Nest's ExceptionsZone (on the Express instance, or in
// `text(options)` before `app.use()` runs). difftest/cases/zone-rethrow-plain.json checks what it
// answers.
import { Logger } from '@nestjs/common';
import { NestFactory } from '@nestjs/core';
import { NestExpressApplication } from '@nestjs/platform-express';
import { text } from 'express';
import { AppModule } from './app.module';

const logger = new Logger('Bootstrap');

async function bootstrap(): Promise<void> {
  logger.log('creating the application');
  let app: NestExpressApplication;
  try {
    app = await NestFactory.create<NestExpressApplication>(AppModule, { abortOnError: false, bufferLogs: false });
  } catch (error) {
    console.error('NestFactory.create() rejected');
    throw error;
  }
  logger.log('created');
  if (process.env.INSTANCE_PROXY) {
    app.getHttpAdapter().getInstance().set('trust proxy', process.env.INSTANCE_PROXY);
  }
  app.set('trust proxy', process.env.TRUSTED_PROXIES ?? 'loopback');
  logger.warn('trust proxy set');
  app.useBodyParser('json', { limit: process.env.JSON_LIMIT ?? '1kb' });
  if (process.env.TEXT_LIMIT) {
    app.use(text({ limit: process.env.TEXT_LIMIT }));
  }
  await app.listen(Number(process.env.PORT ?? 3000), '127.0.0.1');
  console.log('listening');
}

void bootstrap();
