// @nestjs/schedule (M17): the lines jobs write, compared with real Nest's by
// difftest/schedule.mjs (no routes are read).
import { NestFactory } from '@nestjs/core';
import { AppModule } from './app.module';

async function bootstrap() {
  const app = await NestFactory.create(AppModule);
  await app.listen(Number(process.env.PORT ?? 3000));
}
bootstrap();
