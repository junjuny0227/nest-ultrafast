import { StandardSchemaValidationPipe } from '@nestjs/common';
import { NestFactory, Reflector } from '@nestjs/core';
import { StandardSchemaSerializerInterceptor } from '@nestjs/common';
import { AppModule } from './app.module.js';
import { Fallback } from './schemas.js';

async function bootstrap() {
  const app = await NestFactory.create(AppModule);
  app.useGlobalPipes(new StandardSchemaValidationPipe({ maxErrorMessagesLength: 120 } as object));
  app.useGlobalInterceptors(new StandardSchemaSerializerInterceptor(app.get(Reflector), { schema: Fallback }));
  await app.listen(process.env.PORT ?? 3000);
}
await bootstrap();
