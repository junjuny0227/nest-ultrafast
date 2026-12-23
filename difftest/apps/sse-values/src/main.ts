// Server-sent events (M20) with values that are no MessageEvent (numbers, strings,
// booleans) and with errors once the headers are out, logged by Nest's
// `RouterResponseController` (difftest/logs.mjs compares those lines). Numbers and
// booleans as `data` stall Nest's stream before @nestjs/core 12.1.3, which the binary
// refuses at run time: scripts/ci/drift.mjs leaves this app out below that release.
import { NestFactory } from '@nestjs/core';
import { AppModule } from './app.module';

async function bootstrap() {
  const app = await NestFactory.create(AppModule);
  await app.listen(process.env.PORT ?? 3000);
}
void bootstrap();
