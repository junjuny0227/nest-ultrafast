// `bodyParser: false`, with one JSON parser of the application's own under a path: what
// difftest/wire.mjs sends over raw sockets.
import { NestFactory } from '@nestjs/core';
import type { NestExpressApplication } from '@nestjs/platform-express';
import { json } from 'express';
import { AppModule } from './app.module.js';

async function bootstrap() {
  const app = await NestFactory.create<NestExpressApplication>(AppModule, { bodyParser: false });
  app.use('/body', json({ limit: '1kb' }));
  await app.listen(process.env.PORT ?? 3000);
}
bootstrap();
