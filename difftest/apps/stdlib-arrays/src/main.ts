// Array methods with callbacks (V8's TimSort for `sort`/`toSorted`, comparator call
// order, callbacks that change the array), the other array methods, `Object.keys/values/
// entries/fromEntries/hasOwn` and `JSON.stringify(value, replacer, space)` / `JSON.parse`
// of M12 slice 4, through the built-in registry.
import { NestFactory } from '@nestjs/core';
import { AppModule } from './app.module';

async function bootstrap() {
  const app = await NestFactory.create(AppModule, { logger: false });
  await app.listen(process.env.PORT ?? 3000);
}
void bootstrap();
