// Nest's default body parsers with `rawBody: true` next to the application's own
// `app.use(paths, json())` (Nest then skips its JSON parser, found by name, also for the
// other paths, and still mounts its urlencoded one), settings set on the Express instance
// (`app.getHttpAdapter().getInstance()`), `trust proxy` as a hop count, `query parser`
// off and no ETag.
import { NestFactory } from '@nestjs/core';
import type { NestExpressApplication } from '@nestjs/platform-express';
import express, { type Express } from 'express';
import { AppModule } from './app.module';

function configure(server: Express, hops: number) {
  server.set('trust proxy', hops);
  server.set('etag', false);
}

async function bootstrap() {
  const app = await NestFactory.create<NestExpressApplication>(AppModule, { rawBody: true, logger: false });
  const server = app.getHttpAdapter().getInstance();
  configure(server, Number(process.env.PROXY_HOPS ?? '1'));
  app.getHttpAdapter().getInstance().set('query parser', false);
  app.use(['/echo', '/hooks'], express.json({ limit: '30b', strict: false }));
  if (process.env.HIDE_POWERED_BY === 'yes') {
    app.disable('x-powered-by');
  }
  await app.listen(Number(process.env.PORT ?? 3000));
}
bootstrap();
