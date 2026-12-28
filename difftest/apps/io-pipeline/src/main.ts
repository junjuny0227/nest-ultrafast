// What stands around a message handler on Nest's default adapter, and in which order a client
// gets the answers (difftest/io.mjs).
import { NestFactory } from '@nestjs/core';
import { AppModule } from './app.module.js';

async function bootstrap() {
  const app = await NestFactory.create(AppModule);
  await app.listen(process.env.PORT ?? 3000);
}
bootstrap();
