import { Logger, RequestMethod } from '@nestjs/common';
import { NestFactory } from '@nestjs/core';
import { FastifyAdapter, type NestFastifyApplication } from '@nestjs/platform-fastify';
import { AppModule, CounterService } from './app.module.js';

async function bootstrap() {
  const app = await NestFactory.create<NestFastifyApplication>(AppModule, new FastifyAdapter({}), {
    bufferLogs: true,
    cors: false,
  });
  app.useLogger(new Logger('App'));
  app.setGlobalPrefix('api', { exclude: ['health', { path: 'items/:id', method: RequestMethod.DELETE }] });
  const counter = app.get(CounterService);
  counter.add();
  await app.listen(process.env.PORT ?? 3000, '0.0.0.0', () => {
    Logger.log(`callback ${counter.add()}`, 'Listen');
  });
  const logger = new Logger('Bootstrap');
  const url = await app.getUrl();
  logger.log(url.slice(0, url.lastIndexOf(':')));
}
await bootstrap();
