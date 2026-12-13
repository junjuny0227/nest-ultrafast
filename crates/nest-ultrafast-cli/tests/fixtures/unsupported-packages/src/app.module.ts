import { Module } from '@nestjs/common';
import { ServeStaticModule } from '@nestjs/serve-static';

let where = 'client';
where += '/v2';

@Module({
  imports: [
    ServeStaticModule.forRoot({
      rootPath: where,
      renderPath: '/app',
      serveRoot: '/static/',
      serveStaticOptions: { setHeaders: () => undefined, maxAge: '1d', index: true },
    }),
    ServeStaticModule.forRootAsync({ useFactory: () => [] }),
  ],
})
export class AppModule {}
