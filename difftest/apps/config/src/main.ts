import { NestFactory } from '@nestjs/core';
import { AppModule } from './app.module.js';

async function bootstrap() {
  const app = await NestFactory.create(AppModule);
  // .env sets PORT too: the variable the process was started with wins.
  await app.listen(process.env.PORT ?? 3000);
}
await bootstrap();
