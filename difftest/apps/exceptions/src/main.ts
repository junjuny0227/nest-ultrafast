// try/catch/finally and errors that are no HttpException (M10): catch bindings that hold
// Nest's exceptions (`instanceof`, `getStatus()`, `getResponse()`, `message`), rethrow,
// `finally` across `await`, `return`/`break`/`continue` through `finally`, and
// `throw new Error()` reaching Nest (500 and the `ExceptionsHandler` log line).
import { NestFactory } from '@nestjs/core';
import { AppModule } from './app.module';

async function bootstrap() {
  const app = await NestFactory.create(AppModule);
  await app.listen(process.env.PORT ?? 3000);
}
void bootstrap();
