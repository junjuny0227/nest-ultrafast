// @Req() and @Res() (M10): the request object's reads, @Res({ passthrough: true })
// (status, headers, cookies, then Nest sends the return value) and @Res() owning the
// response (json, send, end, redirect, sendStatus) with Express 5's exact headers.
import { NestFactory } from '@nestjs/core';
import { AppModule } from './app.module';

async function bootstrap() {
  const app = await NestFactory.create(AppModule);
  await app.listen(process.env.PORT ?? 3000);
}
void bootstrap();
