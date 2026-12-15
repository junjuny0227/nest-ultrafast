import { Module } from '@nestjs/common';
import { ConfigModule } from '@nestjs/config';
import { AuthModule } from './auth/auth.module';
import { GuardsModule } from './guards/guards.module';

@Module({
  imports: [ConfigModule.forRoot({ isGlobal: true }), AuthModule, GuardsModule],
})
export class AppModule {}
