import { Controller, Get } from '@nestjs/common';
import { JwtService } from '@nestjs/jwt';

@Controller('global')
export class PlainController {
  constructor(private readonly jwt: JwtService) {}

  @Get('sign')
  sign() {
    return { token: this.jwt.sign({ scope: 'global' }) };
  }
}
