import { Injectable, UnauthorizedException } from '@nestjs/common';
import { PassportStrategy } from '@nestjs/passport';
import { Strategy } from 'passport-local';
import { UsersService } from './users.service';

/** Logs in with `email` and `password` (passport-local with its own field names). */
@Injectable()
export class LocalStrategy extends PassportStrategy(Strategy) {
  constructor(private readonly users: UsersService) {
    super({ usernameField: 'email' });
  }

  async validate(email: string, password: string) {
    const user = this.users.findByEmail(email);
    if (!user) {
      return null;
    }
    if (user.password !== password) {
      throw new UnauthorizedException('Wrong password');
    }
    return { id: user.id, email: user.email, name: user.name };
  }
}
