// @nestjs/schedule (M17): jobs declared with @Cron(), @Interval() and @Timeout(), read
// through HTTP routes that wait for them and answer deterministic summaries.
import { NestFactory } from '@nestjs/core';
import { AppModule } from './app.module';

async function bootstrap() {
  const app = await NestFactory.create(AppModule, { logger: ['error', 'warn'] });
  await app.listen(Number(process.env.PORT ?? 3000));
}
bootstrap();
