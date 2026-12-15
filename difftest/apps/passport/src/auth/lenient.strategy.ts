import { Injectable } from '@nestjs/common';
import { PassportStrategy } from '@nestjs/passport';
import { ExtractJwt, Strategy } from 'passport-jwt';

const LENIENT_SECRET = 'lenient-secret';

/** A named strategy that accepts expired tokens and checks the issuer. */
@Injectable()
export class LenientStrategy extends PassportStrategy(Strategy, 'lenient') {
  constructor() {
    super({
      jwtFromRequest: ExtractJwt.fromAuthHeaderAsBearerToken(),
      ignoreExpiration: true,
      secretOrKey: LENIENT_SECRET,
      issuer: 'passport-difftest',
      algorithms: ['HS256'],
    });
  }

  validate(payload: any) {
    return { sub: payload.sub, lenient: true };
  }
}
