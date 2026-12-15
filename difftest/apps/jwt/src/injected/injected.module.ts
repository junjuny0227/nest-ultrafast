import { Module } from '@nestjs/common';
import { ConfigModule, ConfigService } from '@nestjs/config';
import { JwtModule } from '@nestjs/jwt';
import { AsyncFactoryController, ConfigFactoryController, MixedFactoryController, ProviderFactoryController } from './injected.controllers';
import { SecretsModule } from './secrets.module';
import { SecretsService } from './secrets.service';

// The registerAsync() form of most real applications: the factory gets ConfigService.
@Module({
  imports: [
    JwtModule.registerAsync({
      imports: [ConfigModule],
      inject: [ConfigService],
      useFactory: (config: ConfigService) => ({
        secret: config.get<string>('JWT_SECRET'),
        signOptions: { expiresIn: config.get('JWT_EXPIRES') },
      }),
    }),
  ],
  controllers: [ConfigFactoryController],
})
export class ConfigFactoryModule {}

// An async factory with a body: getOrThrow, a default value, `{ infer: true }`.
@Module({
  imports: [
    JwtModule.registerAsync({
      imports: [ConfigModule],
      inject: [ConfigService],
      useFactory: async (config: ConfigService) => {
        const secret = config.getOrThrow<string>('JWT_SECRET');
        const issuer = config.get('JWT_ISSUER', { infer: true });
        return {
          secret: `${secret}-async`,
          signOptions: { expiresIn: config.get('JWT_MISSING_TTL', '45m'), issuer: issuer ?? 'no-issuer' },
        };
      },
    }),
  ],
  controllers: [AsyncFactoryController],
})
export class AsyncFactoryModule {}

// A factory that injects a provider of the application and awaits its method.
@Module({
  imports: [
    JwtModule.registerAsync({
      imports: [SecretsModule],
      inject: [SecretsService],
      useFactory: async (secrets: SecretsService) => ({
        secret: await secrets.secretAsync(),
        signOptions: { expiresIn: secrets.ttl() },
      }),
    }),
  ],
  controllers: [ProviderFactoryController],
})
export class ProviderFactoryModule {}

// Both at once, and the same form in an application's own custom provider.
@Module({
  imports: [
    ConfigModule,
    SecretsModule,
    JwtModule.registerAsync({
      imports: [ConfigModule, SecretsModule],
      inject: [ConfigService, SecretsService],
      useFactory: (config: ConfigService, secrets: SecretsService) => ({
        secret: secrets.secret(),
        signOptions: { expiresIn: config.get<number>('JWT_MISSING_TTL', 90), issuer: config.get('JWT_EXPIRES') },
      }),
    }),
  ],
  providers: [
    {
      provide: 'GREETING',
      inject: [ConfigService, SecretsService],
      useFactory: (config: ConfigService, secrets: SecretsService) => `${config.get('GREETING_NAME', 'nobody')} ${secrets.secret()} ${secrets.ttl()}`,
    },
  ],
  controllers: [MixedFactoryController],
})
export class MixedFactoryModule {}

@Module({
  imports: [ConfigFactoryModule, AsyncFactoryModule, ProviderFactoryModule, MixedFactoryModule],
})
export class InjectedModule {}
