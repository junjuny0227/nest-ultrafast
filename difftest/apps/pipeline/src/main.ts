import { ValidationPipe } from '@nestjs/common';
import { NestFactory } from '@nestjs/core';
import { AppModule } from './app.module';
import { EnvelopeInterceptor } from './common/envelope.interceptor';
import { UserGuard } from './common/user.guard';

async function bootstrap() {
  const app = await NestFactory.create(AppModule);
  app.useGlobalPipes(new ValidationPipe());
  app.useGlobalGuards(new UserGuard());
  app.useGlobalInterceptors(new EnvelopeInterceptor());
  await app.listen(process.env.PORT ?? 3000);
  console.log(`pipeline app listening on ${await app.getUrl()}`);
}
void bootstrap();
