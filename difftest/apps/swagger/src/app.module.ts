import { Module } from '@nestjs/common';
import { CatsModule } from './cats/cats.module';
import { InternalController } from './internal.controller';

@Module({
  imports: [CatsModule],
  controllers: [InternalController],
})
export class AppModule {}
