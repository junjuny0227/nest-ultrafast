import { Injectable } from '@nestjs/common';
import { ConfigService } from '@nestjs/config';
import { PassportStrategy } from '@nestjs/passport';
import { ExtractJwt, Strategy } from 'passport-jwt';

const TOKEN_HEADER = 'x-access-token';

/** The other extractors, tried in turn, and `passReqToCallback`. */
@Injectable()
export class ExtractStrategy extends PassportStrategy(Strategy, 'extract') {
  constructor(config: ConfigService) {
    const secret = config.getOrThrow<string>('JWT_SECRET');
    super({
      jwtFromRequest: ExtractJwt.fromExtractors([
        ExtractJwt.fromHeader(TOKEN_HEADER),
        ExtractJwt.fromUrlQueryParameter('token'),
        ExtractJwt.fromBodyField('token'),
        ExtractJwt.fromAuthHeaderWithScheme('JWT'),
      ]),
      secretOrKey: secret,
      passReqToCallback: true,
    });
  }

  validate(req: any, payload: any) {
    return { sub: payload.sub, method: req.method };
  }
}
