// Forms of gateways that applications write and the other `ws-*` apps do not have
// (difftest/ws.mjs): the options of the adapter, values computed at startup, decorators on
// the class, a base class, `useClass`, clients without a type and what is set on them.
import { NestFactory } from '@nestjs/core';
import { WsAdapter } from '@nestjs/platform-ws';
import { AppModule } from './app.module.js';

const LIMITS = { maxPayload: 2000, maxConcurrentMessages: Number(process.env.WS_CONCURRENT ?? 2) };

async function bootstrap() {
  const app = await NestFactory.create(AppModule);
  const adapter = new WsAdapter(app, LIMITS);
  app.useWebSocketAdapter(adapter);
  await app.listen(process.env.PORT ?? 3000);
}
bootstrap();
