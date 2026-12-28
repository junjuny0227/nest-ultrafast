// An ordinary chat on Nest's default adapter (difftest/io.mjs): a namespace, rooms, a token in
// the handshake, pushes from a service, CORS from the environment, acknowledgements.
import { NestFactory } from '@nestjs/core';
import { AppModule } from './app.module.js';

async function bootstrap() {
  const app = await NestFactory.create(AppModule);
  await app.listen(process.env.PORT ?? 3000);
}
bootstrap();
