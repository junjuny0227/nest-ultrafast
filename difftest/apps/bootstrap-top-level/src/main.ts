import type { INestApplication } from '@nestjs/common';
import { ConfigService } from '@nestjs/config';
import { NestFactory } from '@nestjs/core';
import { ExpressAdapter, type NestExpressApplication } from '@nestjs/platform-express';
import { AppModule, Notes } from './app.module.js';

const HOST = '127.0.0.1';

function configure(app: INestApplication, line: string): number {
  app.setGlobalPrefix('api');
  return app.get(Notes).add(line);
}

// No bootstrap function: the application is a `const` of the module, and what follows runs
// in the order it is written.
export const app = await NestFactory.create<NestExpressApplication>(AppModule, new ExpressAdapter());
const notes = app.get(Notes);
notes.add('created');
const count = configure(app, `configured ${app.get(ConfigService).get<string>('NAME', 'nobody')}`);
const second = await app.get(Notes).later(`count ${count}`);
const [first, ...others] = app.get(Notes).all();
app.get(Notes).add(`${second}: ${first} and ${others.length} more`);
if (app.get(ConfigService).get('MISSING') === undefined) (await app.resolve(Notes)).add('nothing is missing');

// The port straight from the configuration.
await app.listen(app.get(ConfigService).getOrThrow('PORT'), HOST, () => {
  notes.add(`up after ${app.get(Notes).all().length}`);
});
const url = await app.getUrl();
notes.add(url.slice(0, url.lastIndexOf(':')));
app.get(Notes).add(Number(app.get(ConfigService).get('PORT')) > 0 ? 'a port' : 'no port');
// The same instance each time, whoever asks.
const same = [app.get(Notes) === app.get(Notes), (await app.resolve(Notes)) !== app.get(Notes)];
notes.add(`${same.join(' ')} ${typeof app.get(Notes)} ${app.get(Notes) ? 'there' : 'missing'}`);
