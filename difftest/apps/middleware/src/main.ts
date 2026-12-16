// Application middleware in main.ts (M15 B4): `app.use()` of functions written there
// and declared in another file, path mounts (`req.url` relative to the mount), order
// against CORS and Nest's default body parsers, `next(err)` with an HttpException and an
// Error, a throw, error middleware (four parameters), an async middleware, helmet with
// its defaults and with options, and cookie-parser with a secret.
import { BadRequestException, ForbiddenException, Logger } from '@nestjs/common';
import { NestFactory } from '@nestjs/core';
import { NestExpressApplication } from '@nestjs/platform-express';
import cookieParser from 'cookie-parser';
import { json, NextFunction, Request, Response } from 'express';
import helmet from 'helmet';
import { AppModule } from './app.module';
import { noindex, requestTag } from './middleware';

async function bootstrap() {
  const app = await NestFactory.create<NestExpressApplication>(AppModule, {
    logger: ['error', 'warn'],
  });
  const gateLog = new Logger('Gate');
  // Before CORS: its header is on every reply, the preflight's included.
  app.use((req: Request, res: Response, next: NextFunction) => {
    res.setHeader('X-Inline', `${req.method} ${req.path}`);
    res.setHeader('X-Body-Seen', typeof req.body);
    res.setHeader('Vary', 'X-Inline');
    next();
  });
  app.enableCors({ origin: 'https://a.example' });
  app.use('/helmet', helmet());
  app.use(
    '/custom',
    helmet({
      contentSecurityPolicy: false,
      crossOriginResourcePolicy: { policy: 'cross-origin' },
      hsts: { maxAge: 60, preload: true },
      referrerPolicy: { policy: ['origin', 'unsafe-url'] },
      frameguard: { action: 'deny' },
      xPoweredBy: false,
    }),
  );
  app.use(cookieParser(process.env.COOKIE_SECRET));
  app.use(noindex);
  app.use(['/mounted', '/other'], requestTag);
  app.use('/parsed', json());
  app.use('/parsed', (req: Request, res: Response, next: NextFunction) => {
    res.setHeader('X-Parsed', JSON.stringify(req.body ?? null));
    next();
  });
  app.use('/gate', (req: Request, res: Response, next: NextFunction) => {
    const block = req.headers['x-block'];
    if (block === 'json') {
      gateLog.warn(`blocked ${req.method} ${req.originalUrl}`);
      res.status(403).json({ blocked: true, url: req.url, query: req.query });
      return;
    }
    if (block === 'redirect') {
      res.redirect('/elsewhere');
      return;
    }
    if (block === 'http') {
      next(new ForbiddenException('gate closed'));
      return;
    }
    if (block === 'handled') {
      return next(new ForbiddenException('handled by the error middleware'));
    }
    if (block === 'error') {
      next(new Error('gate broke'));
      return;
    }
    if (block === 'throw') {
      throw new BadRequestException('thrown in middleware');
    }
    if (block === 'typed-error') {
      res.setHeader('Content-Type', 'text/plain');
      next(new ForbiddenException('typed'));
      return;
    }
    if (block === 'text') {
      res.setHeader('Content-Type', 'text/plain');
      res.status(202).send('accepted by the gate');
      return;
    }
    next();
  });
  app.use('/gate', (err: unknown, req: Request, res: Response, next: NextFunction) => {
    if (err instanceof ForbiddenException && err.message === 'handled by the error middleware') {
      res.status(451).json({ handled: err.message, path: req.path });
      return;
    }
    if (req.headers['x-recover'] === 'yes') {
      // Without an error, Express goes on with the routes.
      next();
      return;
    }
    next(err);
  });
  app.use(async (req: any, res: Response, next: NextFunction) => {
    const tag = await Promise.resolve('async');
    if (req.tag === undefined) req.tag = tag;
    res.setHeader('X-Async', tag);
    next();
  });
  await app.listen(Number(process.env.PORT ?? 3000));
}
bootstrap();
