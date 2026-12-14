// The bootstrap as real applications write it (difftest/startup.mjs compares what it
// prints at startup, difftest/cases/bootstrap-forms.json what it answers): an exported
// `const` of an async arrow function instead of `async function bootstrap()`, `const`s
// of literals and `process.env` reads in the entry file and in the function, the port
// from one of them through `Number()`, the global prefix from a `const`, and the
// `NestFactory.create()` options whose other value changes nothing a request or the
// startup output shows (`bufferLogs: true`, `abortOnError: false`).
import { NestFactory } from '@nestjs/core';
import { AppModule } from './app.module';

const DEFAULT_PORT = '3000';
const API_PREFIX = 'api';
const GREETING = `forms ${process.env.GREETING_SUFFIX ?? 'default'}`;
const LOUD = process.env.LOUD === 'yes';

export const bootstrap = async () => {
  const port = Number(process.env.PORT ?? DEFAULT_PORT);
  const banner = LOUD ? `${GREETING}!` : GREETING;
  const app = await NestFactory.create(AppModule, {
    bufferLogs: true,
    abortOnError: false,
  });
  const prefix = API_PREFIX;
  app.setGlobalPrefix(prefix);
  app.enableShutdownHooks();
  await app.listen(port);
  console.log(`${banner} listening on ${port}`);
  console.log(`url ${await app.getUrl()}, loud: ${LOUD}`);
};

void bootstrap();
