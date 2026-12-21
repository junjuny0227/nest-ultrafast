import { Module } from '@nestjs/common';
import { HooksController } from './hooks.controller';
import { ByCtor, ByProperty, Leaf, Mid, Mixed } from './hooks.services';

// Listed against the dependency order, so that the order inside one hierarchy level
// (registration order) differs from the order between levels.
@Module({
  controllers: [HooksController],
  providers: [Mixed, ByCtor, ByProperty, Mid, Leaf],
})
export class HooksModule {}
