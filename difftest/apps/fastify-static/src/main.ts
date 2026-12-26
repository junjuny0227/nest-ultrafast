import { NestFactory } from '@nestjs/core';
import { FastifyAdapter, type NestFastifyApplication } from '@nestjs/platform-fastify';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { AppModule } from './app.module.js';

const here = dirname(fileURLToPath(import.meta.url));

async function bootstrap() {
  const app = await NestFactory.create<NestFastifyApplication>(AppModule, new FastifyAdapter());
  const root = join(here, '..', 'public');
  app.useStaticAssets({ root, prefix: '/public/' });
  // Another prefix form, several index files, extensions, a lifetime.
  app.useStaticAssets({
    root: join(here, '..', 'public'),
    prefix: '/files',
    decorateReply: false,
    index: ['home.html', 'index.html'],
    extensions: ['html', 'txt'],
    dotfiles: 'ignore',
    maxAge: 1500,
    immutable: true,
  });
  app.useStaticAssets({
    root: resolve('public'),
    prefix: '/deny/',
    decorateReply: false,
    dotfiles: 'deny',
    index: false,
    etag: false,
    lastModified: false,
    maxAge: 1e12,
  });
  app.useStaticAssets({
    root: resolve(process.cwd(), 'public'),
    prefix: '/plain/',
    decorateReply: false,
    acceptRanges: false,
    cacheControl: false,
    wildcard: true,
    redirect: false,
    extensions: ['html'],
    maxAge: -1,
  });
  // Nest hands back the application.
  const same = await app.useStaticAssets({ root: join(here, '..', 'public', 'sub'), prefix: '/public/nested/', decorateReply: false });
  same.useStaticAssets({ root: join(here, '..', 'no-such-directory'), prefix: '/gone/', decorateReply: false });
  await app.listen(process.env.PORT ?? 3000);
}
await bootstrap();
