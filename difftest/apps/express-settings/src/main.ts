// Express settings and body parsers on Nest's application (M15 B2): `bodyParser: false`
// with `rawBody: true`, a path-mounted `json()` of express before the parsers
// `app.useBodyParser()` mounts, `trust proxy` as an address list, `x-powered-by` off, a
// strong `etag`, `useStaticAssets()` with a prefix, and CORS mounted after the static
// files (so they go out without CORS headers, as in Express).
import { NestFactory } from '@nestjs/core';
import { NestExpressApplication } from '@nestjs/platform-express';
import { json } from 'express';
import { join } from 'path';
import { AppModule } from './app.module';

async function bootstrap() {
  const app = await NestFactory.create<NestExpressApplication>(AppModule, {
    bodyParser: false,
    rawBody: true,
    logger: ['error', 'warn'],
  });
  app.set('trust proxy', process.env.TRUSTED_PROXIES ?? 'loopback');
  app.disable('x-powered-by');
  app.set('etag', 'strong');
  app.use('/hooks', json({ limit: '64b' }));
  app.useBodyParser('json', { limit: '1kb' });
  app.useBodyParser('urlencoded', { extended: false, limit: 200 });
  app.useBodyParser('text', { limit: process.env.TEXT_LIMIT });
  app.useBodyParser('raw', { limit: 32 });
  app.useStaticAssets(join(__dirname, '..', 'public'), { prefix: '/static', maxAge: 60000 });
  app.enableCors({ origin: 'https://a.example' });
  await app.listen(Number(process.env.PORT ?? 3000));
}
bootstrap();
