// `Map`, `Set`, their iterators and the iteration protocol of M12 slice 3: `new Map/Set`
// (with an iterable), their methods, insertion order, SameValueZero keys, live iteration
// (`for...of`, `forEach`, spreads, array patterns, `Array.from` while the collection
// changes), one-shot iterators and `iterator.next()`, `Array.from` with a map function and
// over array-likes, and a `Map`/`Set` in JSON, through the built-in registry.
import { NestFactory } from '@nestjs/core';
import { AppModule } from './app.module';

async function bootstrap() {
  const app = await NestFactory.create(AppModule, { logger: false });
  await app.listen(process.env.PORT ?? 3000);
}
void bootstrap();
