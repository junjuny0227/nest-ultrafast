// ParseUUIDPipe options typed only from @nestjs/common 12.1.2 (`version` as a number, `'all'`,
// versions 1, 2, 6 and 8): split out of params-custom, so that app still type-checks against
// @nestjs/common 12.0.0's .d.ts and the drift floor job leaves only this app out
// (scripts/ci/drift.mjs `LEFT_OUT`).
import { NestFactory } from '@nestjs/core';
import { AppModule } from './app.module';

async function bootstrap() {
  const app = await NestFactory.create(AppModule);
  await app.listen(process.env.PORT ?? 3000);
}
void bootstrap();
