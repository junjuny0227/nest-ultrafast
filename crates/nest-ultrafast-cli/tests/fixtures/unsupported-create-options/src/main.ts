import { NestFactory } from '@nestjs/core';
import { AppModule, ObserveModule } from './app.module';

async function bootstrap() {
  const app = await NestFactory.create(AppModule, {
    instrument: ObserveModule as never,
    bufferLogs: false,
    rawBody: true,
    logger: console as never,
    snapshot: 1 as never,
    unknownOption: true,
  } as any);
  await app.listen(3000);
}
bootstrap();
