// Everyday syntax in method bodies (M10): optional chaining, destructuring, parameter
// defaults and patterns, spreads, loops, `switch`, `typeof`, `instanceof`, `== null`.
import { NestFactory } from '@nestjs/core';
import { AppModule } from './app.module';

async function bootstrap() {
  const app = await NestFactory.create(AppModule, { logger: false });
  await app.listen(process.env.PORT ?? 3000);
}
void bootstrap();
