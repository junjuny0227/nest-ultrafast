import { Module } from '@nestjs/common';
import { CacheService } from './cache.service';
import { CollectionsController } from './collections.controller';
import { IterationController } from './iteration.controller';

@Module({
  controllers: [CollectionsController, IterationController],
  providers: [CacheService],
})
export class AppModule {}
