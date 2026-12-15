// Node's built-ins of M12 slice 5 through the built-in registry: `createHash`,
// `createHmac`, `randomBytes`, `timingSafeEqual` of `node:crypto`, `Buffer`, the POSIX
// `node:path` functions, `process.cwd()`, `URL` and `URLSearchParams`, and the promise
// combinators `Promise.allSettled` and `Promise.race`.
import { NestFactory } from '@nestjs/core';
import { AppModule } from './app.module';

async function bootstrap() {
  const app = await NestFactory.create(AppModule, { logger: false });
  await app.listen(process.env.PORT ?? 3000);
}
void bootstrap();
