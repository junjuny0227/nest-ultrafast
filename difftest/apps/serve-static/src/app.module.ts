import { Module } from '@nestjs/common';
import { ServeStaticModule, ServeStaticModuleOptions } from '@nestjs/serve-static';
import { join } from 'path';
import { AppController } from './app.controller';

// Mounted at /assets: no fallthrough (express.static answers every request under it),
// its own index file, extensions, a year-long cache and denied dotfiles.
const assets: ServeStaticModuleOptions = {
  rootPath: join(__dirname, '..', 'assets'),
  serveRoot: '/assets',
  serveStaticOptions: {
    fallthrough: false,
    index: ['start.html'],
    extensions: ['txt', 'html'],
    maxAge: 3_600_500,
    immutable: true,
    dotfiles: 'deny',
  },
};

@Module({
  imports: [
    ServeStaticModule.forRoot(assets, {
      // Under the global prefix (/api/docs), without validators or ranges, no
      // directory redirects, dotfiles served, `readme.html` as the index.
      rootPath: join(__dirname, '..', 'docs'),
      serveRoot: '/docs',
      useGlobalPrefix: true,
      serveStaticOptions: {
        etag: false,
        lastModified: false,
        cacheControl: false,
        acceptRanges: false,
        redirect: false,
        dotfiles: 'allow',
        index: 'readme.html',
      },
    }),
    // A single-page app at the root: every other GET falls back to index.html,
    // except the API and the health check.
    ServeStaticModule.forRoot({
      rootPath: join(__dirname, '..', 'public'),
      exclude: ['/api/{*rest}', '/health'],
    }),
  ],
  controllers: [AppController],
})
export class AppModule {}
