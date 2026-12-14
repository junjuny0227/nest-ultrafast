import { Module } from '@nestjs/common';
import { ConfigModule, registerAs } from '@nestjs/config';
import { AppController } from './app.controller.js';
import { FeatureModule } from './feature/feature.module.js';
import settings, { region } from './settings.js';

@Module({
  imports: [
    ConfigModule.forRoot({
      override: true,
      skipProcessEnv: true,
      load: [settings, registerAs('region', region)],
    }),
    FeatureModule,
  ],
  controllers: [AppController],
  providers: [
    {
      provide: 'SETTINGS',
      useFactory: () => ({ region: process.env.REGION ?? 'none', debug: process.env.DEBUG === '1' }),
    },
  ],
})
export class AppModule {}
