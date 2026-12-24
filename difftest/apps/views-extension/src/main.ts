// Server-side views (M22) without `app.setViewEngine()`: Express loads the engine a view's
// own extension names (`page.hbs`). The views directory is an array of one, which the log
// of a missing view shows, and the data comes from the request.
import { NestFactory } from '@nestjs/core';
import { NestExpressApplication } from '@nestjs/platform-express';
import { AppModule } from './app.module';

async function bootstrap() {
  const app = await NestFactory.create<NestExpressApplication>(AppModule);
  app.setBaseViewsDir(['pages']);
  await app.listen(process.env.PORT ?? 3000);
}
void bootstrap();
