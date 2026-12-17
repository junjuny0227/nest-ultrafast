// A `.catch()` handler that exits with status 3, attached when `bootstrap()` is called.
// difftest/startup.mjs compares a throw while the modules load (LOAD_FAIL: module-level
// code of zone.service.ts, before `bootstrap()` runs and the handler is attached, so
// Node's uncaught exception, status 1) with a create() that rejects (the handler).
import { NestFactory } from '@nestjs/core';
import { AppModule } from './app.module';

async function bootstrap(): Promise<void> {
  const app = await NestFactory.create(AppModule, { abortOnError: false });
  await app.listen(Number(process.env.PORT ?? 3000), '127.0.0.1');
  console.log('listening');
}

bootstrap().catch(() => {
  console.error('the start failed');
  process.exit(3);
});
