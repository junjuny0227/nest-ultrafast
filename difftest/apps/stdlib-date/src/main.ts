// The JavaScript `Date` of M12 slice 2: `new Date(...)`, `Date.UTC`, `Date.parse`, the
// getters, setters and formats of `Date.prototype`, `Date` arithmetic, comparison,
// `instanceof` and JSON, through the built-in registry. The cases run with `TZ=UTC`
// (cases/stdlib-date.env.json): local time is reproduced in UTC only.
import { NestFactory } from '@nestjs/core';
import { AppModule } from './app.module';

async function bootstrap() {
  const app = await NestFactory.create(AppModule, { logger: false });
  await app.listen(process.env.PORT ?? 3000);
}
void bootstrap();
