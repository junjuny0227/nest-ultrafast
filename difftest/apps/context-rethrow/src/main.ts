// A standalone application context with `abortOnError: false` (Nest's ExceptionsZone
// rethrows: the code catches Nest's errors and reads their text) and `bufferLogs: true`
// (a context's `useLogger()` flushes the buffer; a failed `init()` flushes it too).
import { Logger } from '@nestjs/common';
import { NestFactory } from '@nestjs/core';
import { AppModule, JobsService, OtherModule } from './app.module';

const context = 'Bootstrap';

async function bootstrap() {
  const app = await NestFactory.createApplicationContext(AppModule, { abortOnError: false, bufferLogs: true });
  const logger = new Logger(context);
  logger.log('buffered until useLogger()');
  console.log('before useLogger');
  app.useLogger(['log', 'warn', 'error']);
  console.log('after useLogger');
  try {
    app.get('NO_SUCH_TOKEN');
  } catch (error) {
    if (error instanceof Error) console.log('get threw:', error.message);
  }
  try {
    app.select(OtherModule);
  } catch (error) {
    if (error instanceof Error) console.log('select threw:', error.message);
  }
  const jobs = app.get(JobsService);
  console.log('jobs:', jobs.run());
  await app.close();
  logger.log('closed');
}
bootstrap().catch(() => {
  console.error('bootstrap failed');
  process.exit(3);
});
