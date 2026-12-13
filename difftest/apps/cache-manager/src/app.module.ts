import { CacheModule } from '@nestjs/cache-manager';
import { Module } from '@nestjs/common';
import { ItemsModule } from './items/items.module';
import { LocalModule } from './local/local.module';
import { StoreModule } from './store/store.module';

@Module({
  // A global cache whose entries live a minute unless a handler says otherwise.
  imports: [CacheModule.register({ isGlobal: true, ttl: 60_000 }), ItemsModule, StoreModule, LocalModule],
})
export class AppModule {}
