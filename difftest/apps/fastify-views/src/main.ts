import { NestFactory } from '@nestjs/core';
import { FastifyAdapter, type NestFastifyApplication } from '@nestjs/platform-fastify';
import handlebars from 'handlebars';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { AppModule } from './app.module.js';

const __dirname = dirname(fileURLToPath(import.meta.url));

async function bootstrap() {
  const app = await NestFactory.create<NestFastifyApplication>(AppModule, new FastifyAdapter());
  app.setGlobalPrefix('v');
  // The global prefix does not move the mount.
  app
    .setViewEngine({ templates: join(__dirname, '..', 'views'), engine: { handlebars } })
    .useStaticAssets({ root: join(__dirname, '..', 'views'), prefix: '/views' });
  await app.listen(process.env.PORT ?? 3000);
}
await bootstrap();
