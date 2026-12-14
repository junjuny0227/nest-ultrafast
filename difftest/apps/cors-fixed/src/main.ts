// The `cors` option with one fixed origin, methods as a string, an empty
// `allowedHeaders` (which reflects the requested headers), a zero max age and a 200
// for answered preflights; the host a fixed address.
import { NestFactory } from '@nestjs/core';
import { AppModule } from './app.module';

async function bootstrap() {
  const app = await NestFactory.create(AppModule, {
    cors: {
      origin: 'https://fixed.example',
      methods: 'GET,PUT',
      allowedHeaders: '',
      maxAge: 0,
      optionsSuccessStatus: 200,
    },
  });
  await app.listen(process.env.PORT ?? 3000, '127.0.0.1');
  console.log(`cors-fixed at ${await app.getUrl()}`);
}

void bootstrap();
