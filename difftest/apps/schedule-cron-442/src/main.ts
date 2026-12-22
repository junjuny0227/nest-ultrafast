// cron 4.4.2 imported by the application itself, without @nestjs/schedule (M17b): its
// own copy (this app's package.json; @nestjs/schedule's 4.4.0 stays at the root), whose
// DST answers differ from 4.4.0's. Routes answer dates of fixed instants and of next
// January 1st, and flags of a job made at run time.
import { NestFactory } from '@nestjs/core';
import { AppModule } from './app.module';

async function bootstrap() {
  const app = await NestFactory.create(AppModule, { logger: false });
  await app.listen(process.env.PORT ?? 3000);
}
void bootstrap();
