import { NestFactory } from '@nestjs/core';
import { AppModule } from './app.module';

const APP_NAME = process.env['APP_NAME'] || 'imported';
const VERSION = 2;
const LABEL = `${APP_NAME} v${VERSION}`;

export async function bootstrap(): Promise<void> {
  const port = parseInt(process.env.PORT || '3000', 10);
  const app = await NestFactory.create(AppModule);
  app.setGlobalPrefix(VERSION > 1 ? 'v2' : 'v1');
  await app.listen(port);
  const shown = port > 1023 ? `port ${port}` : `privileged port ${port}`;
  console.log(`${LABEL} listening on ${shown}`);
  console.log(`next version: ${VERSION + 1}`);
}
