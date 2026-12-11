import { Module } from '@nestjs/common';
import { AppController } from './app.controller';
import { CatsModule } from './cats.module';

@Module({
  imports: [CatsModule],
  controllers: [AppController],
})
export class AppModule {}
