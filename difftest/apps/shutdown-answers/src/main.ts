// What an application answers while it shuts down: two slow hooks, and routes of each kind
// of answer (difftest/shutdown.mjs).
import { NestFactory } from '@nestjs/core';
import type { NextFunction, Request, Response } from 'express';
import { AppModule } from './app.module.js';

async function bootstrap() {
  const app = await NestFactory.create(AppModule);
  app.enableCors();
  app.use('/early', (req: Request, res: Response, next: NextFunction) => {
    res.status(202).send('early');
  });
  app.enableShutdownHooks();
  await app.listen(process.env.PORT ?? 3000);
}
bootstrap();
