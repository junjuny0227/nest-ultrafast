import { Module } from '@nestjs/common';
import { CatsModule } from './cats/cats.module';
import { InternalController } from './internal.controller';
import { ValuesController } from './values/values.controller';

@Module({
  imports: [CatsModule],
  controllers: [InternalController, ValuesController],
})
export class AppModule {}
