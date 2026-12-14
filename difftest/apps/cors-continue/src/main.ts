// `app.enableCors()` that reflects any origin and lets preflights go on to the routes
// (`preflightContinue`), the host from a `const` of `process.env.X || '127.0.0.1'`, and
// a `.catch()` handler written as a function expression that warns (format string,
// `const`) and exits with 3
// (difftest/cases/cors-continue.json, difftest/startup.mjs).
import { InternalServerErrorException } from '@nestjs/common';
import { NestFactory } from '@nestjs/core';
import { AppModule } from './app.module';

const HOST = process.env.LISTEN_HOST || '127.0.0.1';

async function bootstrap() {
  const app = await NestFactory.create(AppModule);
  app.enableCors({ origin: true, preflightContinue: true, credentials: false, exposedHeaders: ['X-Total', 'Vary'] });
  await app.listen(process.env.PORT ?? 3000, HOST);
  console.log(`cors-continue at ${await app.getUrl()}`);
  if (process.env.FAIL_AFTER === '1') {
    throw new InternalServerErrorException('failed after listening');
  }
  console.log('after the check');
}

bootstrap().catch(function (error) {
  console.warn('bootstrap failed on %s', HOST);
  process.exit(3);
});
