// More forms of ordinary applications on Nest's default adapter (difftest/io.mjs): guards and
// interceptors written for HTTP around a gateway, `BaseWsExceptionFilter` by itself, and what
// else a gateway's code asks of socket.io's objects.
import { NestFactory } from '@nestjs/core';
import { AppModule } from './app.module.js';

async function bootstrap() {
  const app = await NestFactory.create(AppModule);
  await app.listen(process.env.PORT ?? 3000);
}
bootstrap();
