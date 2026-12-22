// Node's timer globals (M17b): `setTimeout`/`setInterval` with arrow-function callbacks
// that outlive the request, `clearTimeout`/`clearInterval`, and the `Timeout` methods
// (`hasRef`, `ref`, `unref`, `refresh`, `close`). Routes start timers and await a longer
// delay, then answer what the callbacks did: orders, counts and flags, never wall-clock
// readings. With TIMERS_CRASH set, a timer callback throws (difftest/schedule.mjs: the
// process ends with status 1 and Node's error line).
import { NestFactory } from '@nestjs/core';
import { AppModule } from './app.module';

async function bootstrap() {
  const app = await NestFactory.create(AppModule, { logger: false });
  await app.listen(process.env.PORT ?? 3000);
}
void bootstrap();
