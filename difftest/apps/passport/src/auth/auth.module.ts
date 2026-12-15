import { Module } from '@nestjs/common';
import { ConfigService } from '@nestjs/config';
import { JwtModule } from '@nestjs/jwt';
import { PassportModule } from '@nestjs/passport';
import { AuthController } from './auth.controller';
import { ExtractController } from './extract.controller';
import { ExtractStrategy } from './extract.strategy';
import { JwtStrategy } from './jwt.strategy';
import { LenientStrategy } from './lenient.strategy';
import { LocalStrategy } from './local.strategy';
import { PlainLocalStrategy } from './plain-local.strategy';
import { ProfileController } from './profile.controller';
import { UsersService } from './users.service';

@Module({
  imports: [
    PassportModule.register({ defaultStrategy: 'jwt', session: false }),
    JwtModule.registerAsync({
      inject: [ConfigService],
      useFactory: (config: ConfigService) => ({
        secret: config.get<string>('JWT_SECRET'),
        signOptions: { expiresIn: '1h' },
      }),
    }),
  ],
  controllers: [ProfileController, AuthController, ExtractController],
  providers: [UsersService, JwtStrategy, LenientStrategy, LocalStrategy, PlainLocalStrategy, ExtractStrategy],
})
export class AuthModule {}
