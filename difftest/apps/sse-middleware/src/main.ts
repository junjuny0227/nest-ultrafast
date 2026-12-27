// The head of an `@Sse()` stream after the application's middleware (`app.use()`): helmet,
// cookie-parser, Express's own parser and functions of the application, each on its own
// mount and all together. Their headers come before Nest's event-stream headers, in the
// order they were set, and an answer of the exception filter carries them too. The same
// with `enableCors()`: difftest/apps/sse-cors.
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
