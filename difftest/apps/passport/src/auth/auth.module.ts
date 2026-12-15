import { Module } from '@nestjs/common';
import { PassportModule } from '@nestjs/passport';
import { JwtStrategy } from './jwt.strategy';
import { LenientStrategy } from './lenient.strategy';
import { ProfileController } from './profile.controller';

@Module({
  imports: [PassportModule],
  controllers: [ProfileController],
  providers: [JwtStrategy, LenientStrategy],
})
export class AuthModule {}
