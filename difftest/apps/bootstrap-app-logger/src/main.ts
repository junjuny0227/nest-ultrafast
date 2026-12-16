// The application's own LoggerService (M15 B3), with `bufferLogs`: Nest's lines from
// `NestFactory.create()` on (`Starting Nest application...`, the constructor's,
// `InstanceLoader`'s for the one module) wait in the buffer, `app.useLogger()` sets the
// logger from `await app.resolve(AppLogger)`, and `init()` replays them into it with
// `RoutesResolver`'s, `RouterExplorer`'s and `NestApplication`'s. LEVELS=1 also sets
// levels (the logger's `setLogLevels()`); THROW_ON=<message> makes the logger throw for
// that line. difftest/startup.mjs and logs.mjs compare what it prints.
import { Logger } from '@nestjs/common';
import { NestFactory } from '@nestjs/core';
import { AppLogger } from './app.logger';
import { AppModule } from './app.module';

const logger = new Logger('Bootstrap');

async function bootstrap(): Promise<void> {
  const app = await NestFactory.create(AppModule, { bufferLogs: true });
  const appLogger = await app.resolve(AppLogger);
  Logger.log('before useLogger', 'Bootstrap');
  app.useLogger(appLogger);
  if (process.env.LEVELS === '1') {
    app.useLogger(['log', 'error']);
  }
  try {
    await app.listen(Number.parseInt(process.env.PORT ?? '0', 10), '127.0.0.1');
  } catch (error) {
    console.log(`listen failed: ${(error as Error).message}`);
    throw error;
  }
  logger.log('listening');
}

void bootstrap();
