// Servers of Socket.IO on paths and ports of their own, with options (difftest/io.mjs).
import { NestFactory } from '@nestjs/core';
import { IoAdapter } from '@nestjs/platform-socket.io';
import { AppModule } from './app.module.js';

async function bootstrap() {
  const app = await NestFactory.create(AppModule, { cors: true });
  app.setGlobalPrefix('api');
  app.useWebSocketAdapter(new IoAdapter(app, { maxConcurrentMessages: 2, maxWaitingMessages: 3 }));
  await app.listen(process.env.PORT ?? 3000);
}
bootstrap();
