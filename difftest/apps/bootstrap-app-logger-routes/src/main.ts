// The application's own LoggerService (M15 B3) without `bufferLogs`, in an application
// of two modules: Nest's default logger writes `Starting Nest application...` and
// `InstanceLoader`'s lines before `app.useLogger(app.get(AppLogger))`, and the
// application's logger gets `RoutesResolver`'s and `RouterExplorer`'s lines (modules in
// the container's order, the global prefix, the excluded route, a controller without
// routes) and `NestApplication`'s. difftest/startup.mjs and logs.mjs compare them.
import { NestFactory } from '@nestjs/core';
import { AppLogger } from './app.logger';
import { AppModule } from './app.module';

async function bootstrap(): Promise<void> {
  const app = await NestFactory.create(AppModule);
  app.useLogger(app.get(AppLogger));
  app.setGlobalPrefix('api', { exclude: ['health'] });
  await app.listen(Number.parseInt(process.env.PORT ?? '0', 10), '127.0.0.1');
  console.log(`listening on ${await app.getUrl()}`);
}

void bootstrap();
