// Server-side views (M22): `@Render()` on Express with hbs. Two views
// directories, a default layout, every kind of value, errors, and a template that changes
// while the application runs.
import { join } from 'node:path';
import { NestFactory } from '@nestjs/core';
import { NestExpressApplication } from '@nestjs/platform-express';
import { AppModule } from './app.module';

async function bootstrap() {
  const app = await NestFactory.create<NestExpressApplication>(AppModule);
  app.setBaseViewsDir([join(__dirname, '..', 'views'), join(__dirname, '..', 'shared')]);
  app.setViewEngine('hbs');
  await app.listen(process.env.PORT ?? 3000);
}
void bootstrap();
