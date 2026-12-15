import { Injectable } from '@nestjs/common';
import { PassportStrategy } from '@nestjs/passport';
import { Strategy } from 'passport-local';

/** passport-local's default fields (`username`, `password`), no constructor. */
@Injectable()
export class PlainLocalStrategy extends PassportStrategy(Strategy, 'plain-local') {
  validate(username: string, password: string) {
    if (username === 'admin' && password === 'admin') {
      return { username, admin: true };
    }
    return false;
  }
}
