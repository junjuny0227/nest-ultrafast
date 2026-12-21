// A class that extends @nestjs/throttler's ThrottlerGuard, as APP_GUARD (M17).
import { NestFactory } from '@nestjs/core';
import { AppModule } from './app.module';

async function bootstrap() {
  const app = await NestFactory.create(AppModule, { logger: ['error', 'warn'] });
  await app.listen(Number(process.env.PORT ?? 3000));
}
bootstrap();
