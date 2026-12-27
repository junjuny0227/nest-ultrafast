// The head of an `@Sse()` stream with `app.enableCors()`, alone (`/none`) and with the
// application's middleware before it (`/helmet`, `/cookies`, `/json`) and after it (`/fn`),
// as difftest/apps/sse-middleware has it without CORS.
import { NestFactory } from '@nestjs/core';
import { NestExpressApplication } from '@nestjs/platform-express';
import cookieParser from 'cookie-parser';
import { json, NextFunction, Request, Response } from 'express';
import helmet from 'helmet';
import { AppModule } from './app.module';

async function bootstrap() {
  const app = await NestFactory.create<NestExpressApplication>(AppModule, { logger: false });
  app.use(['/helmet', '/all'], helmet());
  app.use(['/cookies', '/all'], cookieParser());
  app.use(['/json', '/all'], json());
  app.enableCors({
    origin: ['https://a.example', 'https://b.example'],
    credentials: true,
    exposedHeaders: ['X-Fn'],
  });
  app.use(['/fn', '/all'], (req: Request, res: Response, next: NextFunction) => {
    res.setHeader('X-Fn', `${req.method} ${req.path}`);
    res.setHeader('Cache-Control', 'max-age=60');
    res.setHeader('Content-Type', 'text/plain');
    res.setHeader('Vary', 'X-Tenant');
    res.cookie('a', '1');
    res.cookie('b', '2');
    res.status(202);
    next();
  });
  await app.listen(process.env.PORT ?? 3000);
}
void bootstrap();
