import { ValidationPipe } from '@nestjs/common';
import { NestFactory } from '@nestjs/core';
import { DocumentBuilder, SwaggerModule } from '@nestjs/swagger';
import { AppModule } from './app.module';
import { Owner } from './owners/owner.dto';

async function bootstrap() {
  const app = await NestFactory.create(AppModule);
  app.setGlobalPrefix('api');
  app.useGlobalPipes(new ValidationPipe({ whitelist: true }));

  const config = new DocumentBuilder()
    .setTitle('Cats example')
    .setDescription('The cats API, documented by @nestjs/swagger')
    .setVersion('1.0')
    .addTag('cats', 'Cats and their colors')
    .addBearerAuth()
    .addServer('https://cats.example.com', 'production')
    .build();
  const document = SwaggerModule.createDocument(app, config);
  // Outside the global prefix: Express's own 404 answers what Swagger does not serve.
  SwaggerModule.setup('docs', app, document);
  // Under the prefix, with options; the document lists an extra model.
  SwaggerModule.setup('reference', app, () => SwaggerModule.createDocument(app, config, { extraModels: [Owner], ignoreGlobalPrefix: true }), {
    useGlobalPrefix: true,
    customSiteTitle: 'Cats reference',
    jsonDocumentUrl: 'reference/openapi.json',
    swaggerOptions: { persistAuthorization: true },
  });
  // Served only when the environment says so, as many applications do.
  if (process.env.SWAGGER_EXTRA === 'on') {
    SwaggerModule.setup('extra/docs', app, document, { ui: false, raw: ['json'] });
  }
  if (process.env.SWAGGER_OFF) {
    SwaggerModule.setup('off', app, document);
  }

  await app.listen(process.env.PORT ?? 3000);
  console.log(`swagger-setup listening on ${await app.getUrl()}`);
}
void bootstrap();
