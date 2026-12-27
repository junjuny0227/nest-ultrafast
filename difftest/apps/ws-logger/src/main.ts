// The application's own logger gets Nest's startup lines, those of the gateways among
// them: where they stand between the modules', the routes' and the last one
// (difftest/ws.mjs). The binary prints them for such a logger only.
import { NestFactory } from '@nestjs/core';
import { WsAdapter } from '@nestjs/platform-ws';
import { AppLogger } from './app.logger.js';
import { AppModule } from './app.module.js';

async function bootstrap() {
  const app = await NestFactory.create(AppModule, { bufferLogs: true });
  app.useWebSocketAdapter(new WsAdapter(app));
  app.useLogger(app.get(AppLogger));
  await app.listen(process.env.PORT ?? 3000);
}
bootstrap();
