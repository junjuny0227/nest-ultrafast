// Server-side views (M22): `@Render()` on Express with hbs. With
// `NODE_ENV=production` (cases/views-production.env.json) Express keeps each view and its
// layout as first rendered. No `app.setBaseViewsDir()`: `views` in the working directory.
import { join } from 'node:path';
import { NestFactory } from '@nestjs/core';
import { NestExpressApplication } from '@nestjs/platform-express';
import { AppModule } from './app.module';

async function bootstrap() {
  const app = await NestFactory.create<NestExpressApplication>(AppModule);
  app.setViewEngine('hbs');
  await app.listen(process.env.PORT ?? 3000);
}
void bootstrap();
