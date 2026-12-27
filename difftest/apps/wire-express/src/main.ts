// Nest's default body parsers with `rawBody: true`, middleware that answers before them
// and a text parser with a limit of its own: what difftest/wire.mjs sends over raw
// sockets.
import { NestFactory } from '@nestjs/core';
import type { NestExpressApplication } from '@nestjs/platform-express';
import type { NextFunction, Request, Response } from 'express';
import { AppModule } from './app.module.js';

async function bootstrap() {
  const app = await NestFactory.create<NestExpressApplication>(AppModule, { rawBody: true });
  app.use('/early', (req: Request, res: Response, next: NextFunction) => {
    if (req.headers['x-early'] === 'no') {
      next();
      return;
    }
    res.status(202).send('early');
  });
  app.useBodyParser('text', { limit: 10 });
  app.enableShutdownHooks();
  await app.listen(process.env.PORT ?? 3000);
}
bootstrap();
