import { NestFactory } from '@nestjs/core';
import { AppModule } from './app.module.js';

async function bootstrap() {
  // No `instrument`: Observe logs that each request produced no spans.
  const app = await NestFactory.create(AppModule, {
    abortOnError: true,
    bodyParser: true,
    cors: false,
    rawBody: false,
  });
  app.setGlobalPrefix('api');
  await app.listen(process.env.PORT ?? 3000);
}
await bootstrap();
