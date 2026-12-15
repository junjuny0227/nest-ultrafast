// Loggers of providers and controllers, each line compared with real Nest by
// difftest/logs.mjs (requests from difftest/cases/logger-providers.json, which
// difftest/run.mjs also answers). `bufferLogs`: the hooks' lines wait for `init()`.
import { NestFactory } from '@nestjs/core';
import { AppModule } from './app.module';

async function bootstrap() {
  const app = await NestFactory.create(AppModule, { bufferLogs: true });
  await app.listen(process.env.PORT ?? 3000);
}
void bootstrap();
