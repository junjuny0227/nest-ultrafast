import { Module } from '@nestjs/common';
import { BuffersController } from './buffers.controller';
import { CryptoController } from './crypto.controller';
import { PathsController } from './paths.controller';
import { PromisesController } from './promises.controller';
import { UrlsController } from './urls.controller';

@Module({
  controllers: [CryptoController, BuffersController, PathsController, UrlsController, PromisesController],
})
export class AppModule {}
