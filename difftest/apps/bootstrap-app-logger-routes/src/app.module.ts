import { Module } from '@nestjs/common';
import { AppLogger } from './app.logger';
import { CatsModule } from './cats.module';
import { EmptyController, HealthController } from './health.controller';

@Module({
  imports: [CatsModule],
  controllers: [HealthController, EmptyController],
  providers: [AppLogger],
})
export class AppModule {}
