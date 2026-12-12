import { RequestMethod } from '@nestjs/common';
import { NestFactory } from '@nestjs/core';
import { AppModule } from './app.module';

declare const module: any;

async function bootstrap() {
  const app = await NestFactory.create(AppModule);
  app.setGlobalPrefix('api/v1/', {
    exclude: [
      'health',
      { path: 'status/:code', method: RequestMethod.GET },
      'legacy/*',
      { path: 'items/{*rest}', method: RequestMethod.DELETE },
      'Mixed/Case/',
    ],
  });
  app.enableShutdownHooks();
  await app.listen(process.env.PORT ?? 3000);

  if (module.hot) {
    module.hot.accept();
    module.hot.dispose(() => app.close());
  }
}
void bootstrap();
