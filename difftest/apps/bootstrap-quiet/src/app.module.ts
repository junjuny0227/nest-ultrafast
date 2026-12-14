import { Module } from '@nestjs/common';
import { ConfigModule } from '@nestjs/config';
import { HooksService } from './hooks.service';

@Module({
  imports: [ConfigModule.forRoot()],
  providers: [HooksService],
})
export class AppModule {}
