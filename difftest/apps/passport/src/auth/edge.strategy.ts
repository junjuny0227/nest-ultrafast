import { Injectable } from '@nestjs/common';
import { ConfigService } from '@nestjs/config';
import { PassportStrategy } from '@nestjs/passport';
import { ExtractJwt, Strategy } from 'passport-jwt';
import { Strategy as LocalStrategy } from 'passport-local';

/**
 * Hands any verified payload on as it is: JSON `null` makes jsonwebtoken throw (it reads
 * `payload.nbf` outside its `try`), other non-object payloads reach `validate`.
 */
@Injectable()
export class RawStrategy extends PassportStrategy(Strategy, 'raw') {
  constructor(config: ConfigService) {
    super({
      jwtFromRequest: ExtractJwt.fromAuthHeaderAsBearerToken(),
      secretOrKey: config.getOrThrow<string>('JWT_SECRET'),
    });
  }

  validate(payload: any) {
    return { payload };
  }
}

/**
 * `algorithms` as a string: jsonwebtoken's `options.algorithms.indexOf(header.alg)` then
 * finds substrings, and a header `alg` that is no string throws at `header.alg.startsWith`.
 */
@Injectable()
export class StringAlgorithmsStrategy extends PassportStrategy(Strategy, 'string-algorithms') {
  constructor(config: ConfigService) {
    super({
      jwtFromRequest: ExtractJwt.fromAuthHeaderAsBearerToken(),
      secretOrKey: config.getOrThrow<string>('JWT_SECRET'),
      algorithms: 'HS256' as any,
    });
  }

  validate(payload: any) {
    return { payload };
  }
}

/** `a[b]` fields: passport-local's `lookup()` throws when `a` is `null`. */
@Injectable()
export class NestedLocalStrategy extends PassportStrategy(LocalStrategy, 'nested-local') {
  constructor() {
    super({ usernameField: 'user[name]', passwordField: 'user[password]' });
  }

  validate(username: string, password: string) {
    return { username, password };
  }
}
