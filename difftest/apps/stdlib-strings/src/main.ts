// The JavaScript standard library calls of M12 slice 1: string, number and `Math`
// methods, URI functions, `Boolean()` and `Array.isArray()`, through the built-in registry.
import { NestFactory } from '@nestjs/core';
import { AppModule } from './app.module';

async function bootstrap() {
  const app = await NestFactory.create(AppModule, { logger: false });
  await app.listen(process.env.PORT ?? 3000);
}
void bootstrap();
