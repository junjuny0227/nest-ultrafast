// Server-sent events (M20): `@Sse()` routes returning Observables of RxJS (`interval`,
// `timer`, `of`, `from`, `EMPTY`, piped through `map`, `filter`, `take` and `tap`),
// compared as transcripts of the event stream (difftest/lib.mjs, `sse` cases): headers,
// framing, ids, the first `\n`, completion, errors before and after the headers, and a
// client that goes away.
import { NestFactory } from '@nestjs/core';
import { AppModule } from './app.module';

async function bootstrap() {
  const app = await NestFactory.create(AppModule, { logger: false });
  await app.listen(process.env.PORT ?? 3000);
}
void bootstrap();
