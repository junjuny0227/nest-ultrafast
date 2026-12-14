import { Module } from '@nestjs/common';
import { ConfigModule } from '@nestjs/config';
import { AppController } from './app.controller.js';

@Module({
  imports: [ConfigModule.forRoot({ ignoreEnvFile: true, isGlobal: true })],
  controllers: [AppController],
  providers: [{ provide: 'SETTINGS', useFactory: () => ({ region: process.env.REGION ?? 'none', debug: process.env.DEBUG === '1' }) }],
})
export class AppModule {}
