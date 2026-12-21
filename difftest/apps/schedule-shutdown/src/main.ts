// @nestjs/schedule (M17): shutdown with a running `waitForCompletion` job, compared
// with real Nest's by difftest/schedule.mjs (SIGTERM in the middle of a tick).
import { NestFactory } from '@nestjs/core';
import { AppModule } from './app.module';

async function bootstrap() {
  const app = await NestFactory.create(AppModule);
  app.enableShutdownHooks();
  await app.listen(Number(process.env.PORT ?? 3000));
}
bootstrap();
