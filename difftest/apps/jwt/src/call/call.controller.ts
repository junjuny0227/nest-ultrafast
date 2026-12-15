import { Controller, ForbiddenException, Get, Query } from '@nestjs/common';
import { JwtService } from '@nestjs/jwt';
import { CALL_SECRET } from '../secrets';

@Controller('call')
export class CallController {
  constructor(private readonly jwt: JwtService) {}

  @Get('sign')
  async sign() {
    return { token: await this.jwt.signAsync({ id: 1 }, { secret: CALL_SECRET, expiresIn: '10m' }) };
  }

  @Get('verify')
  verify(@Query('token') token: string) {
    try {
      return this.jwt.verify(token, { secret: CALL_SECRET });
    } catch {
      throw new ForbiddenException();
    }
  }

  @Get('no-secret')
  noSecret() {
    return { token: this.jwt.sign({ id: 1 }) };
  }
}
