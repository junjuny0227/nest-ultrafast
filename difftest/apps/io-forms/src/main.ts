// Forms of ordinary applications on Nest's default adapter (difftest/io.mjs): clients with
// properties of the application's own, global enhancers, a gateway that extends a class, and
// the ways to reach clients through maps, sets and arrays.
import { ValidationPipe } from '@nestjs/common';
import { NestFactory } from '@nestjs/core';
import { AppModule } from './app.module.js';

async function bootstrap() {
  const app = await NestFactory.create(AppModule);
  app.useGlobalPipes(new ValidationPipe({ whitelist: true, transform: true }));
  app.enableCors({ origin: 'https://http.example' });
  await app.listen(process.env.PORT ?? 3000);
}
bootstrap();
