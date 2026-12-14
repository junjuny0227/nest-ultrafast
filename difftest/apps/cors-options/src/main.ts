// The `cors` option of `NestFactory.create()` with a list of origins, methods and
// allowed headers as arrays, exposed headers, credentials and a max age; the IPv6
// wildcard as host; and a `.catch()` handler that writes a template of a `const` of
// the environment on stderr, sets `process.exitCode` and then calls `process.exit()`
// (difftest/cases/cors-options.json, difftest/startup.mjs).
import { NestFactory } from '@nestjs/core';
import { AppModule } from './app.module';

const ORIGINS = ['https://a.example', 'https://b.example'];
const STAGE = process.env.STAGE ?? 'dev';

const bootstrap = async () => {
  const app = await NestFactory.create(AppModule, {
    cors: {
      origin: ORIGINS,
      methods: ['GET', 'POST'],
      allowedHeaders: ['Content-Type', 'X-Token'],
      exposedHeaders: 'X-Total',
      credentials: true,
      maxAge: 600,
    },
  });
  app.setGlobalPrefix('api');
  await app.listen(Number(process.env.PORT ?? 3000), '::');
  console.log(`cors-options at ${await app.getUrl()}`);
};

void bootstrap().catch(() => {
  console.error(`startup failed in ${STAGE}`);
  process.exitCode = 2;
  process.exit();
});
