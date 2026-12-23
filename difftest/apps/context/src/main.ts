// A standalone application context (`NestFactory.createApplicationContext()`): providers
// got by class and by string token, `select()` of a static and of a dynamic module,
// `{ strict: true }`, `init()` again, the lifecycle hooks, `close()` and a timer that
// keeps the process alive after it. `MISSING` makes one `get()`/`select()` throw in
// Nest's ExceptionsZone (status 1), or, on a selected context, outside it.
import { Logger } from '@nestjs/common';
import { NestFactory } from '@nestjs/core';
import { AppModule, SETTINGS } from './app.module';
import { AppService, UnprovidedService } from './app.service';
import { ItemsModule } from './items/items.module';
import { ItemsService } from './items/items.service';
import { SettingsModule } from './settings.module';

async function bootstrap() {
  const app = await NestFactory.createApplicationContext(AppModule, { logger: ['log', 'warn', 'error'] });
  console.log('created');
  const service = app.get(AppService);
  console.log('greeting:', service.greet('context'));
  console.log('label:', app.get('SETTINGS_LABEL'));
  console.log('size:', app.select(SETTINGS).get('SETTINGS_SIZE'));
  const items = app.select(ItemsModule).get(ItemsService, { strict: true });
  console.log('strict items:', items.count());
  const resolved = await app.resolve(ItemsService);
  console.log('resolved items:', resolved.count());
  const again = await app.init();
  const same = again.get(AppService);
  console.log('init again:', same.greet('again'));
  const missing = process.env.MISSING;
  if (missing === 'token') app.get('NO_SUCH_TOKEN');
  if (missing === 'class') app.get(UnprovidedService);
  if (missing === 'select') app.select(SettingsModule);
  // The root context's module is Nest's InternalCoreModule: `strict` finds nothing there.
  if (missing === 'strict') app.get(AppService, { strict: true });
  if (missing === 'strict-other') app.select(ItemsModule).get(AppService, { strict: true });
  if (missing === 'selected') app.select(ItemsModule).get('NO_SUCH_TOKEN');
  const logger = new Logger('Bootstrap');
  logger.log('closing');
  await app.close();
  console.log('closed');
  if (process.env.CLOSE_TWICE) {
    await app.close();
    console.log('closed twice');
  }
  setTimeout(() => console.log('a timer after close'), 20);
  setTimeout(() => console.log('an unref timer'), 5000).unref();
}
bootstrap();
