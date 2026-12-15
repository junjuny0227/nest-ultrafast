import { Module } from '@nestjs/common';
import { ConfigModule, ConfigService } from '@nestjs/config';
import { SecretsService } from './secrets.service';

// The second injected class is provided by no module.
@Module({
  imports: [ConfigModule],
  providers: [
    {
      provide: 'GREETING',
      inject: [ConfigService, SecretsService],
      useFactory: (config: ConfigService, secrets: SecretsService) => `${config.get('NAME')} ${secrets.secret()}`,
    },
  ],
})
export class AppModule {}
