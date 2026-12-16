import { INestApplication, ValidationPipe } from '@nestjs/common';

// A helper that takes the application (canvhq's `setupApp(app)`).
export function setupApp(app: INestApplication): void {
  app.setGlobalPrefix('api', { exclude: ['health'] });
  app.useGlobalPipes(new ValidationPipe({ whitelist: true }));
  app.enableShutdownHooks();
}
