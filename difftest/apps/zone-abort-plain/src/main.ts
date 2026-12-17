// Nest's ExceptionsZone with `abortOnError: true`, no `bufferLogs` and no `.catch()`
// handler.
// difftest/startup.mjs compares what it prints and its exit status with real Nest when a
// provider's constructor or factory throws in `NestFactory.create()`, and when a method
// of the application throws (`app.set('trust proxy', ...)`, `app.useBodyParser()`); and
// when a throw happens outside Nest's ExceptionsZone (on the Express instance, or in
// `text(options)` before `app.use()` runs). Node runs no JavaScript after the zone's
// `process.exit(1)`: neither the `finally` around `app.set()` nor `meanwhile()`, which
// waits on a microtask. difftest/cases/zone-abort-plain.json checks what it answers.
import { Logger } from '@nestjs/common';
import { NestFactory } from '@nestjs/core';
import { NestExpressApplication } from '@nestjs/platform-express';
import { text } from 'express';
import { AppModule } from './app.module';

const logger = new Logger('Bootstrap');

async function meanwhile(): Promise<void> {
  await null;
  console.log('meanwhile: after a microtask');
}

async function trustProxy(app: NestExpressApplication): Promise<void> {
  try {
    app.set('trust proxy', process.env.TRUSTED_PROXIES ?? 'loopback');
  } finally {
    console.log('after app.set()');
  }
}

async function bootstrap(): Promise<void> {
  logger.log('creating the application');
  let app: NestExpressApplication;
  try {
    app = await NestFactory.create<NestExpressApplication>(AppModule, { abortOnError: true });
  } catch (error) {
    console.error('NestFactory.create() rejected');
    throw error;
  }
  logger.log('created');
  if (process.env.INSTANCE_PROXY) {
    app.getHttpAdapter().getInstance().set('trust proxy', process.env.INSTANCE_PROXY);
  }
  await Promise.all([meanwhile(), trustProxy(app)]);
  logger.warn('trust proxy set');
  app.useBodyParser('json', { limit: process.env.JSON_LIMIT ?? '1kb' });
  if (process.env.TEXT_LIMIT) {
    app.use(text({ limit: process.env.TEXT_LIMIT }));
  }
  await app.listen(Number(process.env.PORT ?? 3000), '127.0.0.1');
  console.log('listening');
}

void bootstrap();
