import { INestApplication, Logger } from '@nestjs/common';
import { NestFactory } from '@nestjs/core';
import { ExpressAdapter } from '@nestjs/platform-express';
import { AppModule } from './app.module';
import { corsOrigins } from './config';
import { WrapInterceptor } from './wrap.interceptor';

// `createApp()` in a file of its own returns the application (dx-desk, invoicerr).
export async function createApp(): Promise<INestApplication> {
  if (process.env.FAIL_CREATE === '1') {
    throw new Error('cannot create');
  }
  const app = await NestFactory.create(AppModule, new ExpressAdapter(), { abortOnError: false });
  const log = new Logger('CreateApp');
  log.log('created');
  // A global interceptor registered in a branch (drive-server-wip).
  if (process.env.WITH_WRAP !== 'no') {
    app.useGlobalInterceptors(new WrapInterceptor());
  }
  // CORS options computed when the binary starts.
  const origins = corsOrigins();
  app.enableCors({
    origin: origins.length > 0 ? origins : true,
    credentials: process.env.CORS_CREDENTIALS === 'yes',
    exposedHeaders: ['x-request-id', 'x-trace'],
    maxAge: Number(process.env.CORS_MAX_AGE ?? '600'),
    methods: origins.length > 1 ? ['GET', 'POST'] : 'GET',
  });
  return app;
}
