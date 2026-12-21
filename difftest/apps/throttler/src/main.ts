// @nestjs/throttler with ThrottlerGuard as APP_GUARD (M17). `trust proxy` makes
// `req.ip` the client address of `X-Forwarded-For`, so cases choose the tracker.
import { NestFactory } from '@nestjs/core';
import { NestExpressApplication } from '@nestjs/platform-express';
import { AppModule } from './app.module';

async function bootstrap() {
  const app = await NestFactory.create<NestExpressApplication>(AppModule, { logger: ['error', 'warn'] });
  app.set('trust proxy', true);
  await app.listen(Number(process.env.PORT ?? 3000));
}
bootstrap();
