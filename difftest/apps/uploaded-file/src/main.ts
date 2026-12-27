// `@UploadedFile()` and `@UploadedFiles()` read `request.file` and `request.files`: what
// multer stored, or what the application set there itself, however it did (a member, an
// element, `Object.assign()`, a helper, a middleware, a parameter decorator).
import { NestFactory } from '@nestjs/core';
import { NextFunction, Response } from 'express';
import { AppModule } from './app.module';

async function bootstrap() {
  const app = await NestFactory.create(AppModule, { logger: false });
  app.use('/set/middleware', (req: any, res: Response, next: NextFunction) => {
    req.file = 'from middleware';
    next();
  });
  await app.listen(process.env.PORT ?? 3000);
}
void bootstrap();
