// Caught errors read and printed (M11): `e.message`, `e.name`, `String(e)`, `${e}`,
// `e.toString()` and `e?.message` of errors of the application, of Nest's HttpExceptions
// and of jsonwebtoken (through @nestjs/jwt), and the same errors printed by `Logger`
// (`error(message, e)`, `error(e)`, `error(message, e.stack)`) and `console`.
import { NestFactory } from '@nestjs/core';
import { AppModule } from './app.module';

async function bootstrap() {
  const app = await NestFactory.create(AppModule);
  await app.listen(process.env.PORT ?? 3000);
}
void bootstrap();
