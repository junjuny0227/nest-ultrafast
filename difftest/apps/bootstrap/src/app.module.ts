import { Module } from '@nestjs/common';
import { CoreModule } from './core/core.module';
import { HealthController, LegacyController, MixedController, RootController } from './routes/misc.controller';
import { ItemsController } from './routes/items.controller';
import { StatusController } from './routes/status.controller';
import { UsersModule } from './users/users.module';

@Module({
  imports: [CoreModule, UsersModule],
  controllers: [RootController, HealthController, StatusController, LegacyController, ItemsController, MixedController],
})
export class AppModule {}
