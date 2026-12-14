// `app.enableCors()` with the `cors` middleware's defaults (any origin, preflights
// answered with 204 and the requested headers reflected), the host from the
// environment with a default, and `bootstrap().catch()` that writes a line on stderr
// and one on stdout and exits with status 1, also when the statements after
// `app.listen()` throw (difftest/cases/cors-default.json, difftest/startup.mjs). The
// handler does not read the error: its text is Node's, which the binary does not
// reproduce (docs/diagnostics.md#nu0006-unsupported-bootstrap).
import { InternalServerErrorException } from '@nestjs/common';
import { NestFactory } from '@nestjs/core';
import { AppModule } from './app.module';

async function bootstrap() {
  const app = await NestFactory.create(AppModule);
  app.enableCors();
  await app.listen(process.env.PORT ?? 3000, process.env.BIND_HOST ?? '0.0.0.0');
  console.log(`cors-default at ${await app.getUrl()}`);
  if (process.env.FAIL_AFTER === '1') {
    throw new InternalServerErrorException('failed after listening');
  }
  console.log('after the check');
}

bootstrap().catch((error) => {
  console.error('Fatal bootstrap error');
  console.log('exiting with', 1, 'from', process.env.BIND_HOST ?? 'the default host');
  process.exit(1);
});
