import { Module } from '@nestjs/common';
import { CatsService } from './cats.service';
import { ConfigModule } from './config.module';

@Module({
  imports: [ConfigModule.register({ name: 'cats' })],
  providers: [CatsService],
})
export class AppModule {}
