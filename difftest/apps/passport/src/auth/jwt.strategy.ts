import { ForbiddenException, Injectable, UnauthorizedException } from '@nestjs/common';
import { ConfigService } from '@nestjs/config';
import { PassportStrategy } from '@nestjs/passport';
import { ExtractJwt, Strategy } from 'passport-jwt';

/** The usual bearer-token strategy: the secret comes from ConfigService. */
@Injectable()
export class JwtStrategy extends PassportStrategy(Strategy) {
  constructor(config: ConfigService) {
    super({
      jwtFromRequest: ExtractJwt.fromAuthHeaderAsBearerToken(),
      ignoreExpiration: false,
      secretOrKey: config.getOrThrow<string>('JWT_SECRET'),
    });
  }

  async validate(payload: any) {
    if (payload.sub === 'blocked') {
      throw new UnauthorizedException('Session no longer valid');
    }
    if (payload.sub === 'forbidden') {
      throw new ForbiddenException();
    }
    if (payload.sub === 'nobody') {
      return null;
    }
    if (payload.sub === 'pair') {
      return [{ userId: payload.sub }, { scope: 'pair' }];
    }
    return { userId: payload.sub, username: payload.username, roles: payload.roles };
  }
}
