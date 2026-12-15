import { Injectable } from '@nestjs/common';
import { JwtService } from '@nestjs/jwt';

@Injectable()
export class AuthService {
  constructor(private readonly jwt: JwtService) {}

  async login(username: string) {
    return { access_token: await this.jwt.signAsync({ username, sub: 7 }) };
  }
}
