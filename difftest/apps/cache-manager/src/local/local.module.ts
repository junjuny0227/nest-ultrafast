import { CacheModule } from '@nestjs/cache-manager';
import { Module } from '@nestjs/common';
import { LocalController } from './local.controller';

// Its own cache: the module's import wins over the global one, for the interceptor
// and for the injected cache alike.
@Module({
  imports: [CacheModule.register()],
  controllers: [LocalController],
})
export class LocalModule {}
